//! Runtime union of bundled block data and blocks discovered in client jars.

use crate::assets::{open_zip, Layers, BLOCKSTATES};
use crate::error::Result;
use crate::registry::{build_registry, BlockInfo, BlockRegistry};
use crate::report::Report;
use crate::version;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

mod family;
pub use family::{family, Family};

/// Search catalog ids by normalized name, ordered by exact, prefix, suffix,
/// then substring matches. Results within each rank are alphabetical.
pub fn search<'a>(
    catalog: &'a BlockCatalog,
    query: &str,
    family_filter: Option<Family>,
    limit: usize,
) -> Vec<&'a CatalogBlock> {
    let query = normalize_name(query);
    let mut matches: Vec<_> = catalog
        .blocks()
        .iter()
        .filter_map(|block| {
            if family_filter.is_some_and(|filter| family(&block.info.id) != filter) {
                return None;
            }
            let name = normalize_name(&block.info.id);
            let rank = match_name(&name, &query)?;
            Some((rank, block))
        })
        .collect();
    matches.sort_by(|(rank_a, a), (rank_b, b)| {
        rank_a.cmp(rank_b).then_with(|| a.info.id.cmp(&b.info.id))
    });
    matches
        .into_iter()
        .take(limit)
        .map(|(_, block)| block)
        .collect()
}

/// Search catalog ids using technical id and localized human names.
pub fn search_localized<'a>(
    catalog: &'a BlockCatalog,
    query: &str,
    family_filter: Option<Family>,
    lang: crate::lang::UiLang,
    limit: usize,
) -> Vec<&'a CatalogBlock> {
    let norm_query = normalize_name(query);
    let mut matches: Vec<_> = catalog
        .blocks()
        .iter()
        .filter_map(|block| {
            if family_filter.is_some_and(|filter| family(&block.info.id) != filter) {
                return None;
            }
            if !catalog.names().matches_query(&block.info.id, query, lang) {
                return None;
            }
            let name = normalize_name(&block.info.id);
            let rank = match_name(&name, &norm_query).unwrap_or(4);
            Some((rank, block))
        })
        .collect();
    matches.sort_by(|(rank_a, a), (rank_b, b)| {
        rank_a.cmp(rank_b).then_with(|| a.info.id.cmp(&b.info.id))
    });
    matches
        .into_iter()
        .take(limit)
        .map(|(_, block)| block)
        .collect()
}

/// Return the closest catalog ids, combining edit distance and search rank.
pub fn suggest(catalog: &BlockCatalog, name: &str, n: usize) -> Vec<String> {
    let query = normalize_name(name);
    let mut candidates: Vec<_> = catalog
        .blocks()
        .iter()
        .map(|block| {
            let candidate = normalize_name(&block.info.id);
            let edit = damerau_levenshtein(&query, &candidate);
            let ranked_search = match_name(&candidate, &query).unwrap_or(4);
            let distance = edit.min(ranked_search);
            let length_delta = candidate.len().abs_diff(query.len());
            (distance, length_delta, block.info.id.clone())
        })
        .collect();
    candidates.sort();
    candidates
        .into_iter()
        .take(n)
        .map(|(_, _, id)| id)
        .collect()
}

fn normalize_name(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .strip_prefix("minecraft:")
        .unwrap_or(&name.trim().to_ascii_lowercase())
        .replace(' ', "_")
}

fn match_name(candidate: &str, query: &str) -> Option<usize> {
    if candidate == query {
        Some(0)
    } else if candidate.starts_with(query) {
        Some(1)
    } else if candidate.ends_with(query) {
        Some(2)
    } else if candidate.contains(query) {
        Some(3)
    } else {
        None
    }
}

fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut matrix = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in matrix.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, value) in matrix[0].iter_mut().enumerate() {
        *value = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            matrix[i][j] = (matrix[i - 1][j] + 1)
                .min(matrix[i][j - 1] + 1)
                .min(matrix[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                matrix[i][j] = matrix[i][j].min(matrix[i - 2][j - 2] + 1);
            }
        }
    }
    matrix[a.len()][b.len()]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockSource {
    Bundled,
    Jar,
    Both,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CatalogBlock {
    pub info: BlockInfo,
    pub source: BlockSource,
}

#[derive(Debug, Clone)]
pub struct BlockCatalog {
    blocks: Vec<CatalogBlock>,
    jars: Vec<PathBuf>,
    packs: Vec<PathBuf>,
    baked: Option<Arc<crate::model::BakedCache>>,
    names: Arc<crate::lang::BlockNames>,
    measured_colors: Arc<OnceLock<crate::blocks::BlockTable>>,
}

impl BlockCatalog {
    pub fn bundled() -> BlockCatalog {
        Self::from_registry(
            BlockRegistry::bundled(),
            BlockSource::Bundled,
            vec![],
            vec![],
        )
    }

    pub fn from_client(
        jars: &[PathBuf],
        packs: &[PathBuf],
        report: &dyn Report,
    ) -> Result<BlockCatalog> {
        let registry = build_registry(jars, report)?;
        if let Some(newest) = jars.iter().max_by_key(|path| {
            open_zip(path)
                .ok()
                .and_then(|mut zip| crate::assets::read_version(&mut zip).ok().map(|v| v.1))
                .unwrap_or(i64::MIN)
        }) {
            let mut zip = open_zip(newest)?;
            let (name, world_version) = crate::assets::read_version(&mut zip).map_err(|e| {
                crate::error::CanteraError::ColorTable(format!("{}: {e}", newest.display()))
            })?;
            if version::find(&name).is_err() {
                version::register(&name, world_version as i32);
            }
        }

        let bundled = BlockRegistry::bundled();
        let jar_map: BTreeMap<_, _> = registry.blocks.iter().map(|b| (b.id.as_str(), b)).collect();
        let bundled_map: BTreeMap<_, _> =
            bundled.blocks.iter().map(|b| (b.id.as_str(), b)).collect();
        let mut ids: BTreeSet<String> = jar_map
            .keys()
            .chain(bundled_map.keys())
            .map(|s| (*s).to_string())
            .collect();

        // Packs may add blockstates; read them in priority order (first pack wins).
        let mut layers = Layers(
            packs
                .iter()
                .chain(jars)
                .map(|p| open_zip(p))
                .collect::<Result<Vec<_>>>()?,
        );
        ids.extend(
            layers
                .block_names()
                .into_iter()
                .map(|name| format!("minecraft:{name}")),
        );
        let mut blocks = Vec::with_capacity(ids.len());
        for id in ids {
            let bundled_info = bundled_map.get(id.as_str()).copied();
            let jar_info = jar_map.get(id.as_str()).copied();
            let mut info = jar_info
                .or(bundled_info)
                .cloned()
                .unwrap_or_else(|| BlockInfo {
                    id: id.clone(),
                    added: registry.generated_from.last().cloned().unwrap_or_default(),
                    properties: BTreeMap::new(),
                });
            let block_name = id.strip_prefix("minecraft:").unwrap_or(&id);
            if let Some(json) = layers.json(&format!("{BLOCKSTATES}{block_name}.json")) {
                if packs
                    .iter()
                    .any(|p| archive_has(p, &format!("{BLOCKSTATES}{block_name}.json")))
                {
                    info.properties = crate::registry::state_properties(&json)
                        .into_iter()
                        .map(|(k, v)| (k, v.into_iter().collect()))
                        .collect();
                }
            }
            let source = match (bundled_info.is_some(), jar_info.is_some()) {
                (true, true) => BlockSource::Both,
                (true, false) => BlockSource::Bundled,
                (false, _) => BlockSource::Jar,
            };
            blocks.push(CatalogBlock { info, source });
        }
        let baked = Some(Arc::new(crate::model::BakedCache::new(
            jars,
            packs,
            Arc::new(crate::report::NoReport),
        )?));
        let names = Arc::new(crate::lang::BlockNames::from_archives(jars, packs)?);
        Ok(BlockCatalog {
            blocks,
            jars: jars.to_vec(),
            packs: packs.to_vec(),
            baked,
            names,
            measured_colors: Arc::new(OnceLock::new()),
        })
    }

    fn from_registry(
        registry: &BlockRegistry,
        source: BlockSource,
        jars: Vec<PathBuf>,
        packs: Vec<PathBuf>,
    ) -> Self {
        Self {
            blocks: registry
                .blocks
                .iter()
                .cloned()
                .map(|info| CatalogBlock { info, source })
                .collect(),
            jars,
            packs,
            baked: None,
            names: Arc::new(crate::lang::BlockNames::empty()),
            measured_colors: Arc::new(OnceLock::new()),
        }
    }

    pub fn get(&self, id: &str) -> Option<&CatalogBlock> {
        let base = crate::blockstate::base_id(id);
        self.blocks
            .binary_search_by(|b| b.info.id.as_str().cmp(base))
            .ok()
            .map(|i| &self.blocks[i])
    }

    pub fn blocks(&self) -> &[CatalogBlock] {
        &self.blocks
    }
    pub fn jars(&self) -> &[PathBuf] {
        &self.jars
    }
    pub fn packs(&self) -> &[PathBuf] {
        &self.packs
    }
    pub fn baked(&self) -> Option<&crate::model::BakedCache> {
        self.baked.as_deref()
    }
    pub fn names(&self) -> &crate::lang::BlockNames {
        &self.names
    }
    pub fn names_arc(&self) -> &Arc<crate::lang::BlockNames> {
        &self.names
    }

    /// Per-face measurements are computed once for this catalog instance.
    pub fn measured_colors(&self) -> &crate::blocks::BlockTable {
        self.measured_colors
            .get_or_init(|| crate::colorgen::measure_catalog_uncached(self))
    }
}

fn archive_has(path: &Path, name: &str) -> bool {
    open_zip(path)
        .ok()
        .is_some_and(|mut zip| zip.by_name(name).is_ok())
}

fn active_lock() -> &'static RwLock<Arc<BlockCatalog>> {
    static ACTIVE: OnceLock<RwLock<Arc<BlockCatalog>>> = OnceLock::new();
    ACTIVE.get_or_init(|| RwLock::new(Arc::new(BlockCatalog::bundled())))
}

pub fn active() -> Arc<BlockCatalog> {
    active_lock().read().expect("catalog lock poisoned").clone()
}
pub fn install(catalog: BlockCatalog) {
    *active_lock().write().expect("catalog lock poisoned") = Arc::new(catalog);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::test_jar::Zip;
    use crate::{version, NoReport};
    use std::sync::Mutex;

    static INSTALL_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn search_normalizes() {
        let catalog = BlockCatalog::bundled();
        for query in ["Oak Stairs", "oak_stairs", "minecraft:oak_stairs"] {
            let results = search(&catalog, query, None, 1);
            assert_eq!(results[0].info.id, "minecraft:oak_stairs");
        }
    }

    #[test]
    fn search_ranks_exact_prefix_suffix_contains() {
        let catalog = BlockCatalog::bundled();
        let ids: Vec<_> = search(&catalog, "stone", None, usize::MAX)
            .iter()
            .map(|b| b.info.id.as_str())
            .collect();
        assert_eq!(ids[0], "minecraft:stone");
        let rank = |id: &str| ids.iter().position(|candidate| *candidate == id).unwrap();
        assert!(rank("minecraft:stone_bricks") < rank("minecraft:sandstone"));
        assert!(rank("minecraft:sandstone") < rank("minecraft:redstone_block"));
    }

    #[test]
    fn search_filters_by_family() {
        let catalog = BlockCatalog::bundled();
        let results = search(&catalog, "oak", Some(Family::Wood), 20);
        assert!(!results.is_empty());
        assert!(results.iter().all(|b| family(&b.info.id) == Family::Wood));
    }

    #[test]
    fn suggest_typos() {
        let catalog = BlockCatalog::bundled();
        for (typo, expected) in [
            ("oak_stair", "minecraft:oak_stairs"),
            ("stone_brick", "minecraft:stone_bricks"),
            ("glas", "minecraft:glass"),
            ("redstone_torh", "minecraft:redstone_torch"),
            ("diamon_ore", "minecraft:diamond_ore"),
        ] {
            assert_eq!(suggest(&catalog, typo, 5).first().unwrap(), expected);
        }
    }

    #[test]
    fn client_only_block_is_searchable_with_source_jar() {
        let (_dir, path) = jar();
        let catalog = BlockCatalog::from_client(&[path], &[], &NoReport).unwrap();
        let found = search(&catalog, "copper lantern new", None, 10);
        assert!(found
            .iter()
            .any(|b| b.info.id == "minecraft:copper_lantern_new" && b.source == BlockSource::Jar));
    }

    #[test]
    fn search_2000_under_1ms() {
        if cfg!(debug_assertions) {
            return;
        }
        let catalog = BlockCatalog::bundled();
        let start = std::time::Instant::now();
        for _ in 0..20 {
            let _ = search(&catalog, "stone", None, 40);
        }
        assert!(start.elapsed().as_micros() / 20 < 1_000);
    }

    fn jar() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let mut zip = Zip::new();
        zip.version("26.3", 4950);
        zip.blockstate("stone", r#"{"variants":{"":{"model":"block/stone"}}}"#);
        zip.blockstate("copper_lantern_new", r#"{"variants":{"facing=north":{"model":"block/x"},"facing=south":{"model":"block/x"}}}"#);
        let path = zip.finish(dir.path(), "client.jar");
        (dir, path)
    }

    #[test]
    fn from_client_adds_jar_only_blocks() {
        let (_dir, path) = jar();
        let catalog = BlockCatalog::from_client(&[path], &[], &NoReport).unwrap();
        let block = catalog.get("minecraft:copper_lantern_new").unwrap();
        assert_eq!(block.source, BlockSource::Jar);
        assert_eq!(block.info.properties["facing"], ["north", "south"]);
        assert_eq!(
            catalog.get("minecraft:stone").unwrap().source,
            BlockSource::Both
        );
    }

    #[test]
    fn bundled_blocks_survive_without_jar_entry() {
        let (_dir, path) = jar();
        let catalog = BlockCatalog::from_client(&[path], &[], &NoReport).unwrap();
        assert_eq!(
            catalog.get("minecraft:oak_planks").unwrap().source,
            BlockSource::Bundled
        );
    }

    #[test]
    fn install_switches_active() {
        let _guard = INSTALL_LOCK.lock().unwrap();
        let (_dir, path) = jar();
        install(BlockCatalog::from_client(&[path], &[], &NoReport).unwrap());
        assert!(active().get("minecraft:copper_lantern_new").is_some());
        install(BlockCatalog::bundled());
    }

    #[test]
    fn newer_jar_registers_version() {
        let (_dir, path) = jar();
        let _ = BlockCatalog::from_client(&[path], &[], &NoReport).unwrap();
        assert_eq!(version::find("26.3").unwrap().data_version, 4950);
        assert_eq!(version::latest().name, "26.3");
    }
}

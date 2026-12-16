//! Runtime union of bundled block data and blocks discovered in client jars.

use crate::assets::{open_zip, Layers, BLOCKSTATES};
use crate::error::Result;
use crate::registry::{build_registry, BlockInfo, BlockRegistry};
use crate::report::Report;
use crate::version;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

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
        Ok(BlockCatalog {
            blocks,
            jars: jars.to_vec(),
            packs: packs.to_vec(),
            baked,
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

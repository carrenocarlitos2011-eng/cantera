use super::{BakedModel, BakedQuad, Face};
use crate::assets::{open_zip, Layers};
use crate::report::{Report, Warning};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

type BakeSlot = Arc<std::sync::OnceLock<Arc<BakedModel>>>;
type BakeMap = FxHashMap<(String, u64), BakeSlot>;

/// Lazily baked client models, shared between world and render workers.
pub struct BakedCache {
    layers: Mutex<Layers>,
    report: Arc<dyn Report + Send + Sync>,
    baked: RwLock<BakeMap>,
    warned: Mutex<std::collections::HashSet<String>>,
    bake_count: std::sync::atomic::AtomicUsize,
}

impl std::fmt::Debug for BakedCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BakedCache")
            .field(
                "entries",
                &self.baked.read().map(|m| m.len()).unwrap_or_default(),
            )
            .finish_non_exhaustive()
    }
}

impl BakedCache {
    pub fn new(
        jars: &[PathBuf],
        packs: &[PathBuf],
        report: Arc<dyn Report + Send + Sync>,
    ) -> crate::Result<Self> {
        let layers = packs
            .iter()
            .chain(jars)
            .map(|p| open_zip(p))
            .collect::<crate::Result<Vec<_>>>()?;
        Ok(Self {
            layers: Mutex::new(Layers(layers)),
            report,
            baked: RwLock::new(FxHashMap::default()),
            warned: Mutex::new(std::collections::HashSet::new()),
            bake_count: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    pub fn get(&self, state: &str, seed: u64) -> Arc<BakedModel> {
        let key = (state.to_string(), seed);
        let existing = {
            self.baked
                .read()
                .expect("baked cache lock poisoned")
                .get(&key)
                .cloned()
        };
        let slot = if let Some(found) = existing {
            found
        } else {
            let mut cache = self.baked.write().expect("baked cache lock poisoned");
            Arc::clone(
                cache
                    .entry(key)
                    .or_insert_with(|| Arc::new(std::sync::OnceLock::new())),
            )
        };
        Arc::clone(slot.get_or_init(|| Arc::new(self.bake(state, seed))))
    }

    fn bake(&self, state: &str, seed: u64) -> BakedModel {
        self.bake_count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let fallback = || fallback(state);
        let id = crate::blockstate::base_id(state);
        let name = id.strip_prefix("minecraft:").unwrap_or(id);
        let path = format!("assets/minecraft/blockstates/{name}.json");
        let resolved = {
            let mut layers = self.layers.lock().expect("model layers lock poisoned");
            let Some(bytes) = layers.read(&path) else {
                drop(layers);
                self.warn_once(state);
                return fallback();
            };
            let Ok(blockstate) = serde_json::from_slice::<super::json::BlockState>(&bytes) else {
                drop(layers);
                self.warn_once(state);
                return fallback();
            };
            let props = crate::blockstate::properties(state);
            let refs = super::resolve::select(&blockstate, &props, seed);
            if refs.is_empty() {
                drop(layers);
                self.warn_once(state);
                return fallback();
            }
            let mut parts = Vec::with_capacity(refs.len());
            for reference in refs {
                match super::resolve::resolve(&mut layers, &reference.model) {
                    Ok(model) => parts.push((reference, model)),
                    Err(_) => {
                        drop(layers);
                        self.warn_once(state);
                        return fallback();
                    }
                }
            }
            parts
        };
        super::bake::bake(&resolved)
    }

    fn warn_once(&self, state: &str) {
        if self
            .warned
            .lock()
            .expect("warning set lock poisoned")
            .insert(state.to_string())
        {
            self.report.warn(Warning::ModelFallback {
                id: state.to_string(),
            });
        }
    }

    pub fn warm(&self, states: &[String]) {
        states.par_iter().for_each(|s| {
            self.get(s, 0);
        });
    }

    pub fn textures(&self) -> Vec<Arc<str>> {
        let cache = self.baked.read().expect("baked cache lock poisoned");
        let mut textures: Vec<_> = cache
            .values()
            .filter_map(|slot| slot.get())
            .flat_map(|m| m.quads.iter().map(|q| q.texture.clone()))
            .collect();
        textures.sort_unstable();
        textures.dedup();
        textures
    }

    #[cfg(test)]
    fn bake_count(&self) -> usize {
        self.bake_count.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// Convert the hand-authored fallback shape into baked quads.
pub fn fallback(state: &str) -> BakedModel {
    let shape = crate::shape::shape_of(state);
    let full_cube = matches!(&shape, crate::shape::Shape::Cube);
    if matches!(&shape, crate::shape::Shape::Cross) {
        let quad = |pos, normal| BakedQuad {
            pos,
            uv: [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            texture: Arc::from("cantera:flat"),
            tint: None,
            cull: None,
            normal,
            shade: true,
        };
        return BakedModel {
            quads: vec![
                quad(
                    [[0., 0., 0.], [1., 0., 1.], [1., 1., 1.], [0., 1., 0.]],
                    [-0.707, 0., 0.707],
                ),
                quad(
                    [[1., 0., 1.], [0., 0., 0.], [0., 1., 0.], [1., 1., 1.]],
                    [0.707, 0., -0.707],
                ),
                quad(
                    [[1., 0., 0.], [0., 0., 1.], [0., 1., 1.], [1., 1., 0.]],
                    [0.707, 0., 0.707],
                ),
                quad(
                    [[0., 0., 1.], [1., 0., 0.], [1., 1., 0.], [0., 1., 1.]],
                    [-0.707, 0., -0.707],
                ),
            ],
            occludes: [false; 6],
            full_cube: false,
            translucent_hint: true,
        };
    }
    let boxes = match shape {
        crate::shape::Shape::Cube => vec![([0, 0, 0], [16, 16, 16])],
        crate::shape::Shape::Boxes(boxes) => boxes,
        crate::shape::Shape::Cross => unreachable!(),
    };
    let mut quads = Vec::new();
    let mut occludes = [false; 6];
    for (min, max) in boxes {
        let p = |x: u8, y: u8, z: u8| [x as f32 / 16., y as f32 / 16., z as f32 / 16.];
        let faces = [
            (
                Face::East,
                max[0] == 16,
                [
                    [max[0], min[1], min[2]],
                    [max[0], max[1], min[2]],
                    [max[0], max[1], max[2]],
                    [max[0], min[1], max[2]],
                ],
                [1., 0., 0.],
            ),
            (
                Face::West,
                min[0] == 0,
                [
                    [min[0], min[1], max[2]],
                    [min[0], max[1], max[2]],
                    [min[0], max[1], min[2]],
                    [min[0], min[1], min[2]],
                ],
                [-1., 0., 0.],
            ),
            (
                Face::Up,
                max[1] == 16,
                [
                    [min[0], max[1], min[2]],
                    [min[0], max[1], max[2]],
                    [max[0], max[1], max[2]],
                    [max[0], max[1], min[2]],
                ],
                [0., 1., 0.],
            ),
            (
                Face::Down,
                min[1] == 0,
                [
                    [min[0], min[1], max[2]],
                    [min[0], min[1], min[2]],
                    [max[0], min[1], min[2]],
                    [max[0], min[1], max[2]],
                ],
                [0., -1., 0.],
            ),
            (
                Face::South,
                max[2] == 16,
                [
                    [max[0], min[1], max[2]],
                    [max[0], max[1], max[2]],
                    [min[0], max[1], max[2]],
                    [min[0], min[1], max[2]],
                ],
                [0., 0., 1.],
            ),
            (
                Face::North,
                min[2] == 0,
                [
                    [min[0], min[1], min[2]],
                    [min[0], max[1], min[2]],
                    [max[0], max[1], min[2]],
                    [max[0], min[1], min[2]],
                ],
                [0., 0., -1.],
            ),
        ];
        for (face, boundary, points, normal) in faces {
            let full = boundary
                && match face {
                    Face::East | Face::West => {
                        min[1] == 0 && max[1] == 16 && min[2] == 0 && max[2] == 16
                    }
                    Face::Up | Face::Down => {
                        min[0] == 0 && max[0] == 16 && min[2] == 0 && max[2] == 16
                    }
                    Face::North | Face::South => {
                        min[0] == 0 && max[0] == 16 && min[1] == 0 && max[1] == 16
                    }
                };
            occludes[face.index()] |= full;
            quads.push(BakedQuad {
                pos: points.map(|[x, y, z]| p(x, y, z)),
                uv: [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                texture: Arc::from("cantera:flat"),
                tint: None,
                cull: None,
                normal,
                shade: true,
            });
        }
    }
    BakedModel {
        quads,
        occludes,
        full_cube,
        translucent_hint: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::test_jar::Zip;
    use crate::{CollectReport, NoReport};

    fn cache(
        blockstate: &str,
        model: Option<&str>,
        report: Arc<dyn Report + Send + Sync>,
    ) -> (tempfile::TempDir, BakedCache) {
        let dir = tempfile::tempdir().unwrap();
        let mut zip = Zip::new();
        zip.blockstate("test_block", blockstate);
        if let Some(model) = model {
            zip.file("assets/minecraft/models/block/test.json", model.as_bytes());
        }
        let path = zip.finish(dir.path(), "client.jar");
        let cache = BakedCache::new(&[path], &[], report).unwrap();
        (dir, cache)
    }
    const CUBE: &str = r##"{"textures":{"all":"block/stone"},"elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{"east":{"texture":"#all","cullface":"east"},"west":{"texture":"#all","cullface":"west"},"up":{"texture":"#all","cullface":"up"},"down":{"texture":"#all","cullface":"down"},"south":{"texture":"#all","cullface":"south"},"north":{"texture":"#all","cullface":"north"}}}]}"##;

    #[test]
    fn cache_returns_same_arc() {
        let (_dir, c) = cache(
            r#"{"variants":{"":{"model":"block/test"}}}"#,
            Some(CUBE),
            Arc::new(NoReport),
        );
        assert!(Arc::ptr_eq(
            &c.get("minecraft:test_block", 0),
            &c.get("minecraft:test_block", 0)
        ));
    }
    #[test]
    fn broken_model_falls_back_and_warns_once() {
        let report = Arc::new(CollectReport::default());
        let (_dir, c) = cache(
            r#"{"variants":{"":{"model":"block/missing"}}}"#,
            None,
            report.clone(),
        );
        for _ in 0..3 {
            assert_eq!(
                *c.get("minecraft:test_block", 0),
                fallback("minecraft:test_block")
            );
        }
        assert_eq!(report.warnings().len(), 1);
    }
    #[test]
    fn warm_is_parallel_safe() {
        let (_dir, c) = cache(
            r#"{"variants":{"":{"model":"block/test"}}}"#,
            Some(CUBE),
            Arc::new(NoReport),
        );
        let states: Vec<_> = (0..500)
            .map(|i| format!("minecraft:test_block_{i}"))
            .collect();
        rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap()
            .install(|| c.warm(&states));
        assert_eq!(c.bake_count(), 500);
        c.get("minecraft:test_block_1", 0);
        assert_eq!(c.bake_count(), 500);
    }
    #[test]
    fn concurrent_duplicate_warm_bakes_only_once() {
        let (_dir, c) = cache(
            r#"{"variants":{"":{"model":"block/test"}}}"#,
            Some(CUBE),
            Arc::new(NoReport),
        );
        let states = vec!["minecraft:test_block".to_string(); 500];
        rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap()
            .install(|| c.warm(&states));
        assert_eq!(c.bake_count(), 1);
    }
    #[test]
    fn fallback_matches_shape() {
        let model = fallback("minecraft:oak_slab[type=bottom]");
        assert!(!model.full_cube);
        assert!(model.occludes[Face::Down.index()]);
        assert!(!model.occludes[Face::Up.index()]);
        assert!(model
            .quads
            .iter()
            .all(|q| q.texture.as_ref() == "cantera:flat"));
    }
    #[test]
    fn textures_are_unique_and_sorted() {
        let (_dir, c) = cache(
            r#"{"variants":{"":{"model":"block/test"}}}"#,
            Some(CUBE),
            Arc::new(NoReport),
        );
        c.get("minecraft:test_block", 0);
        assert_eq!(
            c.textures().iter().map(AsRef::as_ref).collect::<Vec<_>>(),
            vec!["block/stone"]
        );
    }
}

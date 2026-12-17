//! The *Terrain…* window: landscapes from noise, then smoothing, erosion,
//! a top layer and water, all as one undoable edit.

use crate::panels::pattern::PatternEditor;
use crate::world_ops::op_edit;
use cantera_world::{
    skip_set, BlockId, Columns, Cuboid, EditedWorld, IBox, IVec3, Layer, NoiseKind, NoiseSpec,
    Pattern, Result, WorldEdit, NO_HEIGHT,
};

/// Fill blocks under the top one, as `World.terrain` does by default.
const FILL_DEPTH: i32 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct TerrainParams {
    /// Columns along x and z.
    pub size: [u32; 2],
    /// `x`, `z` of the first column; `y` is the lowest block written.
    pub origin: IVec3,
    pub noise: NoiseSpec,
    /// Height above `origin.y` the hills are drawn around.
    pub base: i32,
    /// How far above or below `base` the hills reach.
    pub amplitude: f64,
    pub top: PatternEditor,
    pub fill: PatternEditor,
    pub deep: PatternEditor,
    /// Air at or under this height becomes water.
    pub water_level: Option<i32>,
    /// Remove existing blocks above each column's generated surface.
    pub clear_above: bool,
}

impl TerrainParams {
    pub(crate) fn height(&self, noise: f32) -> i32 {
        (self.origin.y as f64 + self.base as f64 + f64::from(noise) * self.amplitude).round() as i32
    }

    pub(crate) fn height_at(&self, x: f64, z: f64) -> i32 {
        self.height(self.noise.at(x, z) as f32)
    }

    pub(crate) fn water_surface(&self) -> Option<i32> {
        self.water_level.filter(|&level| level >= self.origin.y)
    }
}

impl Default for TerrainParams {
    /// Compact default landscape around `origin.y + 16` so it does not build
    /// 60+ layers of stone under a small build.
    fn default() -> Self {
        TerrainParams {
            size: [64, 64],
            origin: IVec3::ZERO,
            noise: NoiseSpec {
                kind: NoiseKind::Perlin,
                seed: 0,
                scale: 256.0,
                octaves: 5,
                lacunarity: 2.0,
                gain: 0.5,
            },
            base: 16,
            amplitude: 12.0,
            top: PatternEditor::new(Some("grass_block")),
            fill: PatternEditor::new(Some("dirt")),
            deep: PatternEditor::new(Some("stone")),
            water_level: None,
            clear_above: true,
        }
    }
}

#[derive(Clone, Debug)]
pub enum TerrainOp {
    Generate(TerrainParams),
    Smooth {
        iterations: u32,
    },
    Erode {
        iterations: u32,
        talus: f32,
    },
    /// Replaces the top `depth` blocks of every column with `block`.
    Overlay {
        depth: i32,
        block: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainTab {
    Generate,
    Smooth,
    Erode,
    Overlay,
}

/// The *Terrain…* window's state: every tab keeps its values.
pub struct TerrainDialog {
    pub tab: TerrainTab,
    pub params: TerrainParams,
    pub water: bool,
    pub water_level: i32,
    pub iterations: u32,
    pub talus: f32,
    pub depth: i32,
    pub block: String,
    pub error: Option<String>,
    pub(crate) map: crate::ui::terrain_map::TerrainMap,
}

impl Default for TerrainDialog {
    fn default() -> Self {
        TerrainDialog {
            tab: TerrainTab::Generate,
            params: TerrainParams::default(),
            water: false,
            water_level: 14,
            iterations: 2,
            talus: 1.0,
            depth: 1,
            block: "sand".into(),
            error: None,
            map: Default::default(),
        }
    }
}

impl TerrainDialog {
    pub fn op(&self) -> TerrainOp {
        match self.tab {
            TerrainTab::Generate => TerrainOp::Generate(TerrainParams {
                water_level: self.water.then_some(self.water_level),
                ..self.params.clone()
            }),
            TerrainTab::Smooth => TerrainOp::Smooth {
                iterations: self.iterations,
            },
            TerrainTab::Erode => TerrainOp::Erode {
                iterations: self.iterations,
                talus: self.talus,
            },
            TerrainTab::Overlay => TerrainOp::Overlay {
                depth: self.depth,
                block: self.block.clone(),
            },
        }
    }
}

fn layer(editor: &PatternEditor) -> Result<Layer> {
    Ok(Layer::Same(editor.to_pattern()?))
}

/// What `op` does to `world`; `region` is where smoothing, erosion and the
/// overlay act (generation places itself from its own size and origin).
pub fn terrain_edit(world: &EditedWorld, region: IBox, op: &TerrainOp) -> Result<WorldEdit> {
    let edit = op_edit(world, |w| {
        match op {
            TerrainOp::Generate(p) => {
                let (top, fill, deep) = (layer(&p.top)?, layer(&p.fill)?, layer(&p.deep)?);
                let cols = Columns {
                    x0: p.origin.x,
                    z0: p.origin.z,
                    nx: p.size[0] as usize,
                    nz: p.size[1] as usize,
                };
                let heights: Vec<i32> = p
                    .noise
                    .grid(cols.x0 as i64, cols.z0 as i64, cols.nx, cols.nz)
                    .iter()
                    .map(|&n| p.height(n))
                    .collect();
                if p.clear_above && !cols.is_empty() {
                    if let Some(bounds) = w.bounds() {
                        let tops = w.column_tops(cols, p.origin.y, bounds.max.y, &skip_set(&[]));
                        for (c, &top_y) in tops.iter().enumerate() {
                            if top_y != NO_HEIGHT && top_y > heights[c] {
                                let x = cols.x0 + (c / cols.nz) as i32;
                                let z = cols.z0 + (c % cols.nz) as i32;
                                let start_y = (heights[c] + 1).max(p.origin.y);
                                for y in start_y..=top_y {
                                    w.set(IVec3::new(x, y, z), BlockId::AIR);
                                }
                            }
                        }
                    }
                }
                w.terrain(cols, &heights, p.origin.y, &top, &fill, FILL_DEPTH, &deep);
                if let (Some(level), false) = (p.water_level, cols.is_empty()) {
                    if level >= p.origin.y {
                        let area = IBox::new(
                            p.origin,
                            IVec3::new(
                                cols.x0 + cols.nx as i32 - 1,
                                level,
                                cols.z0 + cols.nz as i32 - 1,
                            ),
                        );
                        let water = Pattern::Block(BlockId::parse("water")?);
                        w.fill_air(&Cuboid(area), &water);
                    }
                }
            }
            TerrainOp::Smooth { iterations } => w.smooth(region, *iterations, &[]),
            TerrainOp::Erode { iterations, talus } => w.erode(region, *iterations, *talus, &[]),
            TerrainOp::Overlay { depth, block } => {
                let pat = Pattern::Block(BlockId::parse(block.trim())?);
                w.overlay(region, &pat, *depth, &[]);
            }
        }
        Ok(())
    })?;
    Ok(edit.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::{World, WorldChange};
    use std::sync::Arc;

    fn empty() -> EditedWorld {
        EditedWorld::new(Arc::new(World::new()))
    }

    fn small(seed: u64) -> TerrainParams {
        let mut p = TerrainParams {
            size: [16, 16],
            ..TerrainParams::default()
        };
        p.noise.seed = seed;
        p.noise.scale = 16.0;
        p
    }

    fn cells(edit: &WorldEdit) -> Vec<(IVec3, BlockId)> {
        let mut out = Vec::new();
        for c in &edit.changes {
            match c {
                WorldChange::Entity { .. } => {}
                WorldChange::Cell { pos, after, .. } => out.push((*pos, *after)),
                WorldChange::Box { region, after, .. } => {
                    for x in region.min.x..=region.max.x {
                        for y in region.min.y..=region.max.y {
                            for z in region.min.z..=region.max.z {
                                out.push((IVec3::new(x, y, z), *after));
                            }
                        }
                    }
                }
            }
        }
        out.sort_by_key(|c| (c.0.x, c.0.y, c.0.z));
        out
    }

    #[test]
    fn generate_same_seed_same_fingerprint() {
        let region = IBox::new(IVec3::ZERO, IVec3::ONE);
        let gen = |seed| terrain_edit(&empty(), region, &TerrainOp::Generate(small(seed))).unwrap();
        let (a, b, c) = (cells(&gen(7)), cells(&gen(7)), cells(&gen(8)));
        assert!(!a.is_empty());
        assert_eq!(a, b);
        assert_ne!(a, c);
        // Every column is filled from the bottom up.
        assert!(a.iter().any(|c| c.0 == IVec3::new(15, 0, 15)));
    }

    #[test]
    fn generation_uses_weighted_top_pattern() {
        let mut p = small(7);
        p.top.entries = vec![("grass_block".into(), 1), ("sand".into(), 1)];
        p.top.seed = 42;
        let region = IBox::new(IVec3::ZERO, IVec3::ONE);
        let edit = terrain_edit(&empty(), region, &TerrainOp::Generate(p.clone())).unwrap();
        let again = terrain_edit(&empty(), region, &TerrainOp::Generate(p)).unwrap();
        let placed = cells(&edit);
        assert_eq!(placed, cells(&again));
        assert!(placed
            .iter()
            .any(|(_, b)| *b == BlockId::parse("grass_block").unwrap()));
        assert!(placed
            .iter()
            .any(|(_, b)| *b == BlockId::parse("sand").unwrap()));
    }

    #[test]
    fn generation_rejects_invalid_pattern_without_editing_world() {
        let mut p = small(7);
        p.fill.entries.push(("stone_brik".into(), 1));
        let world = empty();
        let error = terrain_edit(
            &world,
            IBox::new(IVec3::ZERO, IVec3::ONE),
            &TerrainOp::Generate(p),
        )
        .unwrap_err();
        assert!(error.to_string().contains("stone_bricks"));
        assert_eq!(world.materialize().total_blocks(), 0);
    }

    #[test]
    fn each_generated_layer_accepts_a_weighted_mix() {
        let mut p = small(1);
        p.base = 5;
        p.amplitude = 0.0;
        p.top.entries = vec![("grass_block".into(), 1), ("sand".into(), 1)];
        p.fill.entries = vec![("dirt".into(), 1), ("gravel".into(), 1)];
        p.deep.entries = vec![("stone".into(), 1), ("andesite".into(), 1)];
        let edit = terrain_edit(
            &empty(),
            IBox::new(IVec3::ZERO, IVec3::ONE),
            &TerrainOp::Generate(p),
        )
        .unwrap();
        let placed = cells(&edit);
        for (y, names) in [
            (5, ["grass_block", "sand"]),
            (4, ["dirt", "gravel"]),
            (0, ["stone", "andesite"]),
        ] {
            for name in names {
                let block = BlockId::parse(name).unwrap();
                assert!(
                    placed.iter().any(|(pos, id)| pos.y == y && *id == block),
                    "{name} at y={y}"
                );
            }
        }
    }

    #[test]
    fn water_fills_only_air_below_level() {
        let mut base = World::new();
        let stone = BlockId::parse("stone").unwrap();
        // Above every hill but under the water line: must stay stone.
        let rock = IVec3::new(3, 120, 3);
        base.set_many(&[(rock, stone)]);
        let world = EditedWorld::new(Arc::new(base));
        let mut p = small(7);
        p.water_level = Some(130);
        p.clear_above = false;
        let region = IBox::new(IVec3::ZERO, IVec3::ONE);
        let placed = cells(&terrain_edit(&world, region, &TerrainOp::Generate(p)).unwrap());
        let water = BlockId::parse("water").unwrap();
        let wet: Vec<_> = placed.iter().filter(|c| c.1 == water).collect();
        assert!(!wet.is_empty());
        assert!(wet.iter().all(|c| c.0.y <= 130));
        assert!(placed.iter().all(|c| c.0 != rock));
        // Water never replaces the ground: it sits on grass, water or the rock.
        let ground = BlockId::parse("grass_block").unwrap();
        for (p, _) in &wet {
            let under = *p - IVec3::Y;
            let below = placed.iter().find(|c| c.0 == under).map(|c| c.1);
            assert!(
                under == rock || below == Some(water) || below == Some(ground),
                "{p}"
            );
        }
    }

    #[test]
    fn dialog_water_toggle_sets_level() {
        let mut d = TerrainDialog::default();
        let level = |d: &TerrainDialog| match d.op() {
            TerrainOp::Generate(p) => p.water_level,
            _ => panic!("not generate"),
        };
        assert_eq!(level(&d), None);
        d.water = true;
        assert_eq!(level(&d), Some(14));
        d.tab = TerrainTab::Erode;
        assert!(matches!(d.op(), TerrainOp::Erode { iterations: 2, .. }));
    }

    #[test]
    fn smooth_on_empty_region_is_noop() {
        let region = IBox::new(IVec3::ZERO, IVec3::new(15, 15, 15));
        for op in [
            TerrainOp::Smooth { iterations: 3 },
            TerrainOp::Erode {
                iterations: 3,
                talus: 1.0,
            },
            TerrainOp::Overlay {
                depth: 2,
                block: "sand".into(),
            },
        ] {
            let edit = terrain_edit(&empty(), region, &op).unwrap();
            assert!(edit.changes.is_empty(), "{op:?}");
        }
    }

    #[test]
    fn lowering_base_or_origin_lowers_existing_terrain() {
        let mut world = empty();
        let region = IBox::new(IVec3::ZERO, IVec3::ONE);
        let mut p = small(7);
        p.amplitude = 0.0;
        p.base = 30;
        let first = terrain_edit(&world, region, &TerrainOp::Generate(p.clone())).unwrap();
        world.apply(&first);
        assert!(!world.get(IVec3::new(4, 30, 4)).is_air());

        p.base = 10;
        let lowered = terrain_edit(&world, region, &TerrainOp::Generate(p.clone())).unwrap();
        world.apply(&lowered);
        assert!(world.get(IVec3::new(4, 30, 4)).is_air());
        assert!(world.get(IVec3::new(4, 11, 4)).is_air());
        assert_eq!(
            world.get(IVec3::new(4, 10, 4)),
            BlockId::parse("grass_block").unwrap()
        );

        p.origin.y = -5;
        p.base = 8;
        let shifted = terrain_edit(&world, region, &TerrainOp::Generate(p)).unwrap();
        world.apply(&shifted);
        assert!(world.get(IVec3::new(4, 10, 4)).is_air());
        assert_eq!(
            world.get(IVec3::new(4, 3, 4)),
            BlockId::parse("grass_block").unwrap()
        );
    }
}

//! The *Tools* menu: connect, weather and stats over what the window shows.

use crate::state::Project;
use crate::world_ops::op_edit;
use cantera_world::{EditedWorld, IBox, Result, WeatherOpts, WorldEdit, MAX_MOSS_RADIUS};

/// The menu needs a build with at least one block.
pub fn tools_enabled(project: &Project) -> bool {
    project
        .world
        .as_ref()
        .and_then(EditedWorld::bounds)
        .is_some()
}

/// Joins fences, walls, panes and stairs in `region`; returns the edit and
/// how many blocks changed.
pub fn connect_edit(world: &EditedWorld, region: IBox) -> Result<(WorldEdit, u64)> {
    op_edit(world, |w| Ok(w.connect(Some(region))))
}

/// Snow, moss and cracks over `region`; returns the edit and how many
/// blocks changed.
pub fn weather_edit(
    world: &EditedWorld,
    region: IBox,
    opts: &WeatherOpts,
) -> Result<(WorldEdit, u64)> {
    op_edit(world, |w| Ok(w.weather(region, opts)))
}

/// What the *Stats* window shows, taken once when it opens.
pub struct Stats {
    pub blocks: u64,
    pub sections: usize,
    pub memory_bytes: usize,
    pub fingerprint: u64,
}

pub fn stats(world: &EditedWorld) -> Stats {
    let w = world.materialize();
    Stats {
        blocks: w.total_blocks(),
        sections: w.section_count(),
        memory_bytes: w.memory_bytes(),
        fingerprint: w.fingerprint(),
    }
}

pub struct WeatherDialog {
    pub open: bool,
    pub snow_on: bool,
    pub snow_above: i32,
    pub moss_on: bool,
    /// `0..=MAX_MOSS_RADIUS`.
    pub moss_near_water: u32,
    /// `0.0..=1.0`.
    pub wear: f64,
    pub seed: u64,
}

impl Default for WeatherDialog {
    fn default() -> Self {
        WeatherDialog {
            open: false,
            snow_on: true,
            snow_above: 80,
            moss_on: true,
            moss_near_water: 3,
            wear: 0.1,
            seed: 0,
        }
    }
}

impl WeatherDialog {
    pub fn options(&self) -> WeatherOpts {
        WeatherOpts {
            snow_above: self.snow_on.then_some(self.snow_above),
            moss_near_water: self
                .moss_on
                .then_some(self.moss_near_water.min(MAX_MOSS_RADIUS)),
            wear: self.wear.clamp(0.0, 1.0),
            seed: self.seed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_core::{GridParams, ModelParams};
    use cantera_world::{BlockId, IVec3, World};
    use std::sync::Arc;

    fn id(s: &str) -> BlockId {
        BlockId::parse(s).unwrap()
    }

    #[test]
    fn connect_edit_counts_changed() {
        let mut w = World::new();
        for p in [
            IVec3::new(0, 0, 0),
            IVec3::new(1, 0, 0),
            IVec3::new(1, 0, 1),
        ] {
            w.set(p, id("oak_fence"));
        }
        let mut world = EditedWorld::new(Arc::new(w));
        let region = world.bounds().unwrap();
        let (edit, n) = connect_edit(&world, region).unwrap();
        assert!(n > 0);
        world.apply(&edit);
        let (again, n2) = connect_edit(&world, region).unwrap();
        assert_eq!(n2, 0);
        assert!(again.changes.is_empty());
    }

    #[test]
    fn weather_edit_is_deterministic() {
        let mut w = World::new();
        for x in 0..8 {
            for z in 0..8 {
                w.set(IVec3::new(x, 0, z), id("stone_bricks"));
                w.set(IVec3::new(x, 1, z), id("stone_bricks"));
            }
        }
        w.set(IVec3::new(9, 1, 4), id("water"));
        let world = EditedWorld::new(Arc::new(w));
        let region = IBox::new(IVec3::new(0, 0, 0), IVec3::new(9, 3, 8));
        let d = WeatherDialog {
            snow_above: 1,
            wear: 0.5,
            seed: 7,
            ..WeatherDialog::default()
        };
        let (a, na) = weather_edit(&world, region, &d.options()).unwrap();
        let (b, nb) = weather_edit(&world, region, &d.options()).unwrap();
        assert!(na > 0);
        assert_eq!(na, nb);
        assert_eq!(a.changes, b.changes);
    }

    #[test]
    fn tools_disabled_without_world() {
        let mut p = Project::new(ModelParams::default(), GridParams::default());
        assert!(!tools_enabled(&p));
        p.world = Some(EditedWorld::new(Arc::new(World::new())));
        assert!(!tools_enabled(&p));
        let mut w = World::new();
        w.set(IVec3::ZERO, id("stone"));
        p.world = Some(EditedWorld::new(Arc::new(w)));
        assert!(tools_enabled(&p));
    }

    #[test]
    fn weather_dialog_clamps() {
        let d = WeatherDialog {
            snow_on: false,
            moss_near_water: 999,
            wear: 3.0,
            ..WeatherDialog::default()
        };
        let o = d.options();
        assert_eq!(o.snow_above, None);
        assert_eq!(o.moss_near_water, Some(MAX_MOSS_RADIUS));
        assert_eq!(o.wear, 1.0);
    }
}

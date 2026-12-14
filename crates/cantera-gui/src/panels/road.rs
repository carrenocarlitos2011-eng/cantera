//! The *Path* tool's road: clicked points joined by a straight road, or
//! by one that finds its own way (A*) when it has a slope limit.

use crate::world_ops::op_edit;
use cantera_world::{
    BlockId, CanteraError, EditedWorld, IVec2, Pattern, Result, RoadRules, WaterMode, WorldEdit,
};

#[derive(Clone, Debug)]
pub struct RoadParams {
    pub width: u32,
    pub block: String,
    /// Blocks the road may rise per block; `None` lays it straight.
    pub max_slope: Option<u32>,
    /// Put before one-block rises (smart road only).
    pub slab: Option<String>,
    pub max_cut: u32,
    pub bridge: bool,
}

impl Default for RoadParams {
    /// `World.road`'s defaults, with the way-finding on.
    fn default() -> Self {
        RoadParams {
            width: 3,
            block: "stone_bricks".into(),
            max_slope: Some(1),
            slab: None,
            max_cut: 2,
            bridge: false,
        }
    }
}

fn pattern(name: &str) -> Result<Pattern> {
    Ok(Pattern::Block(BlockId::parse(name.trim())?))
}

/// The road through `points` (`x`, `z`); with no way between two of them
/// it is an error and nothing is built.
pub fn road_edit(world: &EditedWorld, points: &[IVec2], p: &RoadParams) -> Result<WorldEdit> {
    if points.len() < 2 {
        return Err(CanteraError::InvalidArgument(
            "road: needs at least two points".into(),
        ));
    }
    let pat = pattern(&p.block)?;
    let width = p.width.max(1) as i32;
    let edit = op_edit(world, |w| {
        let Some(slope) = p.max_slope else {
            w.road(points, width, &pat, None, &[]);
            return Ok(());
        };
        let slab = p.slab.as_deref().map(pattern).transpose()?;
        let rules = RoadRules {
            max_slope: slope as f64,
            water: if p.bridge {
                WaterMode::Bridge
            } else {
                WaterMode::Avoid
            },
            max_cut: p.max_cut as i32,
        };
        for leg in points.windows(2) {
            w.road_smart(leg[0], leg[1], width, &pat, slab.as_ref(), &rules, &[])?;
        }
        Ok(())
    })?;
    Ok(edit.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::{IVec3, World};
    use std::sync::Arc;

    /// 20×20 of stone, 5 high for `x < 10` and 11 high beyond: a cliff.
    fn cliff() -> EditedWorld {
        let stone = BlockId::parse("stone").unwrap();
        let mut w = World::new();
        let mut cells = Vec::new();
        for x in 0..20 {
            for z in 0..20 {
                let top = if x >= 10 { 11 } else { 5 };
                for y in 0..=top {
                    cells.push((IVec3::new(x, y, z), stone));
                }
            }
        }
        w.set_many(&cells);
        EditedWorld::new(Arc::new(w))
    }

    #[test]
    fn road_unreachable_is_error_not_line() {
        let w = cliff();
        let pts = [IVec2::new(2, 5), IVec2::new(18, 5)];
        let smart = RoadParams::default();
        assert!(road_edit(&w, &pts, &smart).is_err());
        // The straight road goes over the cliff anyway.
        let straight = RoadParams {
            max_slope: None,
            ..smart.clone()
        };
        assert!(!road_edit(&w, &pts, &straight).unwrap().changes.is_empty());
        // On the low side alone the smart road finds its way.
        let low = [IVec2::new(1, 1), IVec2::new(8, 15)];
        assert!(!road_edit(&w, &low, &smart).unwrap().changes.is_empty());
        assert!(road_edit(&w, &pts[..1], &smart).is_err());
    }
}

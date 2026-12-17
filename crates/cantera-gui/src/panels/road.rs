//! The *Path* tool's road: clicked points joined by a straight road, or
//! by one that finds its own way (A*) when it has a slope limit.

use crate::world_ops::op_edit;
use cantera_world::{
    BlockId, CanteraError, EditKind, EditedWorld, IBox, IVec2, IVec3, Pattern, Result, RoadRules,
    WaterMode, World, WorldEdit,
};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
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

pub fn ground_y(world: &EditedWorld, bounds: IBox, p: IVec3) -> Option<i32> {
    (bounds.min.y..=bounds.max.y)
        .rev()
        .find(|&y| !world.get(IVec3::new(p.x, y, p.z)).is_air())
}

pub fn road_from_nodes(world: &EditedWorld, nodes: &[IVec3], p: &RoadParams) -> Result<WorldEdit> {
    if nodes.len() < 2 || !uses_elevation(world, nodes) {
        let points: Vec<_> = nodes.iter().map(|p| IVec2::new(p.x, p.z)).collect();
        return road_edit(world, &points, p);
    }
    let block = BlockId::parse(p.block.trim())?;
    let mut targets = ribbon(world, nodes, p.width, block);
    if let Some(bounds) = world.bounds() {
        let cuts: Vec<_> = targets
            .iter()
            .flat_map(|&(pos, _)| {
                let top = ground_y(world, bounds, pos).unwrap_or(pos.y);
                ((pos.y + 1)..=top).map(move |y| (pos.with_y(y), BlockId::AIR))
            })
            .collect();
        targets.extend(cuts);
    }
    Ok(world.plan_set(EditKind::Region, &targets))
}

fn uses_elevation(world: &EditedWorld, nodes: &[IVec3]) -> bool {
    world.bounds().is_some_and(|bounds| {
        nodes
            .iter()
            .any(|&node| ground_y(world, bounds, node) != Some(node.y))
    })
}

/// Runs the smart routing rules on a snapshot and retains every road block,
/// even when it already has the requested material.
pub fn smart_preview(
    world: &EditedWorld,
    nodes: &[IVec3],
    p: &RoadParams,
) -> Result<Vec<(IVec3, BlockId)>> {
    if uses_elevation(world, nodes) {
        let block = BlockId::parse(p.block.trim())?;
        return Ok(ribbon(world, nodes, p.width, block));
    }
    let mut snapshot = world.materialize();
    let points: Vec<_> = nodes.iter().map(|p| IVec2::new(p.x, p.z)).collect();
    let mut surface = HashMap::new();
    build_smart_road(&mut snapshot, &points, p, |blocks| {
        surface.extend(blocks.iter().copied())
    })?;
    Ok(surface
        .into_iter()
        .filter(|(_, block)| !block.is_air())
        .collect())
}

/// Surface of the waypoint ribbon, conforming to terrain except where
/// manually elevated waypoints specify the grade.
pub fn ribbon(
    world: &EditedWorld,
    nodes: &[IVec3],
    width: u32,
    block: BlockId,
) -> Vec<(IVec3, BlockId)> {
    let Some(bounds) = world.bounds() else {
        return Vec::new();
    };
    let mut columns = HashMap::new();
    let r = (width.max(1) as f64 - 1.0) * 0.5;
    let reach = r.ceil() as i32;
    for segment in nodes.windows(2) {
        let [a, b] = [segment[0], segment[1]];
        let on_ground =
            ground_y(world, bounds, a) == Some(a.y) && ground_y(world, bounds, b) == Some(b.y);
        let delta = b.as_dvec3() - a.as_dvec3();
        let steps = delta.x.abs().max(delta.z.abs()).max(1.0);
        for (i, center) in crate::tools::bresenham_3d(a.with_y(0), b.with_y(0)).enumerate() {
            let grade = (a.y as f64 + delta.y * i as f64 / steps).round() as i32;
            for dz in -reach..=reach {
                for dx in -reach..=reach {
                    if f64::from(dx * dx + dz * dz) <= r * r + 0.25 {
                        let p = center + IVec3::new(dx, 0, dz);
                        columns.entry((p.x, p.z)).or_insert_with(|| {
                            if on_ground {
                                ground_y(world, bounds, p)
                            } else {
                                Some(grade)
                            }
                        });
                    }
                }
            }
            if !on_ground {
                columns.insert((center.x, center.z), Some(grade));
            }
        }
    }
    columns
        .into_iter()
        .filter_map(|((x, z), y)| Some((IVec3::new(x, y?, z), block)))
        .collect()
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
        if p.max_slope.is_none() {
            w.road(points, width, &pat, None, &[]);
            return Ok(());
        }
        build_smart_road(w, points, p, |_| {})
    })?;
    Ok(edit.0)
}

fn build_smart_road(
    world: &mut World,
    points: &[IVec2],
    params: &RoadParams,
    mut observe: impl FnMut(&[(IVec3, BlockId)]),
) -> Result<()> {
    let pat = pattern(&params.block)?;
    let slab = params.slab.as_deref().map(pattern).transpose()?;
    let rules = RoadRules {
        max_slope: f64::from(params.max_slope.unwrap_or(1)),
        water: if params.bridge {
            WaterMode::Bridge
        } else {
            WaterMode::Avoid
        },
        max_cut: params.max_cut as i32,
    };
    for leg in points.windows(2) {
        let plan = world.plan_smart_road(
            leg[0],
            leg[1],
            params.width.max(1) as i32,
            &pat,
            slab.as_ref(),
            &rules,
            &[],
        )?;
        observe(&plan.blocks);
        world.set_many(&plan.blocks);
    }
    Ok(())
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

    #[test]
    fn preview_keeps_existing_road_cells_and_honors_elevated_nodes() {
        let mut w = cliff();
        let nodes = [IVec3::new(2, 5, 1), IVec3::new(8, 5, 1)];
        let p = RoadParams {
            block: "stone".into(),
            ..RoadParams::default()
        };
        assert!(road_from_nodes(&w, &nodes, &p).unwrap().changes.is_empty());
        let already_built = smart_preview(&w, &nodes, &p).unwrap();
        assert!(nodes
            .iter()
            .all(|point| already_built.iter().any(|(pos, _)| pos == point)));

        let mut elevated = nodes;
        elevated[1].y += 4;
        let preview = smart_preview(&w, &elevated, &p).unwrap();
        assert!(preview.iter().any(|(pos, _)| *pos == elevated[1]));
        let edit = road_from_nodes(&w, &elevated, &p).unwrap();
        w.apply(&edit);
        assert!(preview.iter().all(|&(pos, block)| w.get(pos) == block));

        let lowered = [nodes[0].with_y(3), nodes[1].with_y(3)];
        let edit = road_from_nodes(&w, &lowered, &p).unwrap();
        w.apply(&edit);
        assert_eq!(w.get(lowered[1]), BlockId::parse("stone").unwrap());
        assert!(w.get(lowered[1] + IVec3::Y).is_air());
    }
}

//! Whole-world operations (connect, weather, roofs, terrain...) as undoable
//! edits: the operation runs on a materialized copy and the cells it changed
//! become one [`WorldEdit`] of the edit layer, so they survive a new base.

use crate::tools::Selection;
use cantera_world::{BlockId, EditKind, EditedWorld, IBox, IVec3, SectionKind, World, WorldEdit};
use rayon::prelude::*;

/// Runs `op` on a copy of what `world` shows and returns the edit that makes
/// `world` show the result, plus what `op` returned. `world` is not touched;
/// an error from `op` is returned as is.
pub fn op_edit<T>(
    world: &EditedWorld,
    op: impl FnOnce(&mut World) -> cantera_world::Result<T>,
) -> cantera_world::Result<(WorldEdit, T)> {
    let before = world.materialize();
    let mut after = before.clone();
    let out = op(&mut after)?;
    let cells: Vec<(IVec3, BlockId)> = before
        .changed_sections(&after)
        .into_par_iter()
        .flat_map_iter(|key| {
            let (old, new) = (section_cells(&before, key), section_cells(&after, key));
            (0..4096)
                .filter(|&i| old[i] != new[i])
                .map(|i| (cell_pos(key, i), new[i]))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut edit = world.plan_set(EditKind::Region, &cells);
    let mut positions: Vec<_> = before.entities(None).into_iter().map(|(p, _)| p).collect();
    positions.extend(after.entities(None).into_iter().map(|(p, _)| p));
    positions.sort_unstable_by_key(|p| (p.y, p.z, p.x));
    positions.dedup();
    for pos in positions {
        if before.entity(pos) != after.entity(pos)
            || (after.entity(pos).is_some() && before.get(pos) != after.get(pos))
        {
            let change = world
                .plan_entity(pos, after.get(pos), after.entity(pos).cloned())
                .changes
                .into_iter()
                .rev()
                .find(|c| matches!(c, cantera_world::WorldChange::Entity { .. }))
                .expect("plan_entity always includes an entity change");
            edit.changes.push(change);
        }
    }
    Ok((edit, out))
}

/// The 4096 cells of a section, `x + z*16 + y*256`.
fn section_cells(w: &World, key: IVec3) -> Box<[BlockId; 4096]> {
    let mut out = Box::new([BlockId::AIR; 4096]);
    match w.read_section(key, &mut out) {
        SectionKind::Missing | SectionKind::Cells => {}
        SectionKind::Uniform(b) => out.fill(b),
    }
    out
}

fn cell_pos(key: IVec3, i: usize) -> IVec3 {
    let i = i as i32;
    key * 16 + IVec3::new(i % 16, i / 256, (i / 16) % 16)
}

/// The region a tool works on: the selection, or else every block shown.
pub fn tool_region(sel: Option<Selection>, world: &EditedWorld) -> Option<IBox> {
    match sel {
        Some(s) => Some(IBox::new(s.min(), s.max())),
        None => world.bounds(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::WorldEditStack;
    use std::sync::Arc;

    fn id(s: &str) -> BlockId {
        BlockId::parse(s).unwrap()
    }

    fn fences() -> EditedWorld {
        let mut w = World::new();
        w.set(IVec3::new(0, 0, 0), id("oak_fence"));
        w.set(IVec3::new(1, 0, 0), id("oak_fence"));
        EditedWorld::new(Arc::new(w))
    }

    #[test]
    fn op_edit_connect_is_one_undoable_edit() {
        let mut w = fences();
        let (edit, n) = op_edit(&w, |w| Ok(w.connect(None))).unwrap();
        assert_eq!(n, 2);
        assert_eq!(edit.changes.len(), 2);
        let before = w.get(IVec3::ZERO);
        let mut stack = WorldEditStack::new(1 << 20);
        stack.push(&mut w, edit);
        assert!(
            w.get(IVec3::ZERO).name().contains("east=true"),
            "{}",
            w.get(IVec3::ZERO).name()
        );
        stack.undo(&mut w);
        assert_eq!(w.get(IVec3::ZERO), before);
    }

    #[test]
    fn op_edit_on_empty_world_is_empty() {
        let w = EditedWorld::new(Arc::new(World::new()));
        let (edit, _) = op_edit(&w, |w| Ok(w.connect(None))).unwrap();
        assert!(edit.changes.is_empty());
    }

    #[test]
    fn op_edit_survives_rebase() {
        let mut w = fences();
        let base = w.base().clone();
        let (edit, _) = op_edit(&w, |w| Ok(w.connect(None))).unwrap();
        w.apply(&edit);
        w.rebase(base);
        assert!(w.get(IVec3::new(1, 0, 0)).name().contains("west=true"));
    }

    #[test]
    fn op_edit_error_changes_nothing() {
        let w = fences();
        let r = op_edit(&w, |w| -> cantera_world::Result<()> {
            w.set(IVec3::new(5, 5, 5), id("stone"));
            Err(cantera_world::CanteraError::InvalidArgument("nope".into()))
        });
        assert!(r.is_err());
        assert_eq!(w.get(IVec3::new(5, 5, 5)), BlockId::AIR);
    }

    #[test]
    fn op_edit_sees_writes_far_from_the_build() {
        let w = fences();
        let (edit, _) = op_edit(&w, |w| {
            w.set(IVec3::new(-100, 40, 300), id("stone"));
            Ok(())
        })
        .unwrap();
        assert_eq!(edit.changes.len(), 1);
    }

    #[test]
    fn operation_preserves_entity_changes_and_undoes_them() {
        let mut world = EditedWorld::new(Arc::new(World::new()));
        let nbt = cantera_world::sign(&["copied"], false, "black", false, 4000).unwrap();
        let (edit, ()) = op_edit(&world, |w| {
            w.set(IVec3::ZERO, id("oak_sign"));
            w.set_entity(IVec3::ZERO, nbt.clone());
            Ok(())
        })
        .unwrap();
        let mut history = WorldEditStack::new(1 << 20);
        history.push(&mut world, edit);
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
        history.undo(&mut world);
        assert!(world.materialize().entity(IVec3::ZERO).is_none());
    }

    #[test]
    fn operation_keeps_same_nbt_when_its_owner_changes() {
        let nbt = cantera_world::container("chest", &[], 4000).unwrap();
        let mut base = World::new();
        base.set(IVec3::ZERO, id("chest"));
        base.set_entity(IVec3::ZERO, nbt.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let (edit, ()) = op_edit(&world, |w| {
            w.set(IVec3::ZERO, id("barrel"));
            w.set_entity(IVec3::ZERO, nbt.clone());
            Ok(())
        })
        .unwrap();
        world.apply(&edit);
        assert_eq!(world.materialize().entity(IVec3::ZERO), Some(&nbt));
    }

    #[test]
    fn operation_captures_entity_only_changes() {
        let pos = IVec3::ZERO;
        let mut base = World::new();
        base.set(pos, id("oak_sign"));
        let old = cantera_world::sign(&["old"], false, "black", false, 4000).unwrap();
        let new = cantera_world::sign(&["new"], false, "black", false, 4000).unwrap();
        base.set_entity(pos, old.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let (edit, ()) = op_edit(&world, |w| {
            w.set_entity(pos, new.clone());
            Ok(())
        })
        .unwrap();
        let mut history = WorldEditStack::new(1 << 20);
        history.push(&mut world, edit);
        assert_eq!(world.materialize().entity(pos), Some(&new));
        history.undo(&mut world);
        assert_eq!(world.materialize().entity(pos), Some(&old));
    }

    #[test]
    fn tool_region_prefers_the_selection() {
        let w = fences();
        let sel = Selection {
            a: IVec3::new(3, 3, 3),
            b: IVec3::new(1, 1, 1),
        };
        assert_eq!(
            tool_region(Some(sel), &w),
            Some(IBox::new(IVec3::ONE, IVec3::splat(3)))
        );
        assert_eq!(
            tool_region(None, &w),
            Some(IBox::new(IVec3::ZERO, IVec3::new(1, 0, 0)))
        );
        let empty = EditedWorld::new(Arc::new(World::new()));
        assert_eq!(tool_region(None, &empty), None);
    }
}

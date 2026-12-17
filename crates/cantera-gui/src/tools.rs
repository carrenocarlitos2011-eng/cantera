//! Block editing tools: what a click with each tool does to the world, plus
//! brushes, mirror symmetry and region (selection) operations.

use crate::view::mesher::FACE_DIRS;
use crate::view::pick::{neighbor, Hit};
use cantera_world::{
    BlockId, EditKind, EditedWorld, IBox, Orient, PasteMode, Template, WorldChange, WorldEdit,
};
use glam::{IVec3, Vec3};
use std::collections::{HashMap, HashSet, VecDeque};

/// Lowest and highest buildable block heights; cells outside are dropped.
pub const Y_MIN: i32 = -64;
pub const Y_MAX: i32 = 319;

fn in_height(p: IVec3) -> bool {
    (Y_MIN..=Y_MAX).contains(&p.y)
}

pub fn cycle_block_orientation(block: BlockId, half: bool) -> Option<BlockId> {
    use cantera_core::blockstate::{base_id, join, properties};

    let name = block.name();
    let mut props = properties(&name);
    let choices: &[(&str, &[&str])] = if half {
        &[("half", &["bottom", "top"])]
    } else {
        &[
            ("facing", &["north", "east", "south", "west"]),
            ("axis", &["y", "x", "z"]),
        ]
    };
    for &(key, values) in choices {
        if let Some(value) = props.get_mut(key) {
            if let Some(i) = values.iter().position(|v| *v == value) {
                *value = values[(i + 1) % values.len()].into();
                return Some(BlockId::intern(&join(base_id(&name), &props)));
            }
        }
    }
    None
}

pub enum NodeEdit {
    Insert(usize),
    Move(usize, IVec3),
    Delete(usize),
}

pub fn node_midpoint(a: IVec3, b: IVec3) -> Vec3 {
    (a.as_vec3() + b.as_vec3()) * 0.5
}

pub fn edit_control_node(nodes: &mut Vec<IVec3>, edit: NodeEdit) {
    match edit {
        NodeEdit::Insert(i) if i < nodes.len().saturating_sub(1) => {
            nodes.insert(
                i + 1,
                node_midpoint(nodes[i], nodes[i + 1]).round().as_ivec3(),
            );
        }
        NodeEdit::Move(i, p) if i < nodes.len() => nodes[i] = p,
        NodeEdit::Delete(i) if i < nodes.len() => {
            nodes.remove(i);
        }
        _ => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Orbit,
    Place,
    Remove,
    Paint,
    Eyedropper,
    /// Marks the two corners of a region.
    Select,
    /// Clicks add road points; Enter builds the road.
    Path,
    /// Clicks paste the template on top of the clicked block.
    Paste,
    /// Replaces the connected region of the hit block.
    FloodFill,
}

impl Tool {
    /// Tools in toolbar order; keys 1-8 pick the editing ones.
    pub const ALL: [Tool; 9] = [
        Tool::Orbit,
        Tool::Place,
        Tool::Remove,
        Tool::Paint,
        Tool::Eyedropper,
        Tool::Select,
        Tool::Path,
        Tool::Paste,
        Tool::FloodFill,
    ];

    pub fn label(self, s: &crate::i18n::Strings) -> &'static str {
        match self {
            Tool::Orbit => s.tool_orbit,
            Tool::Place => s.tool_place,
            Tool::Remove => s.tool_remove,
            Tool::Paint => s.tool_paint,
            Tool::Eyedropper => s.tool_eyedropper,
            Tool::Select => s.tool_select,
            Tool::Path => s.tool_path,
            Tool::Paste => s.tool_paste,
            Tool::FloodFill => s.tool_flood_fill,
        }
    }

    /// Tools whose clicks use the brush and the symmetry.
    pub fn uses_brush(self) -> bool {
        matches!(self, Tool::Place | Tool::Remove | Tool::Paint)
    }

    pub fn brush_kind(self) -> Option<EditKind> {
        match self {
            Tool::Place => Some(EditKind::Place),
            Tool::Remove => Some(EditKind::Remove),
            Tool::Paint => Some(EditKind::Paint),
            _ => None,
        }
    }

    pub fn brush_center(self, hit: Hit) -> IVec3 {
        if self == Tool::Place {
            neighbor(hit.cell, hit.face)
        } else {
            hit.cell
        }
    }
}

/// Whether the viewport may react to the pointer; floating cards on top win.
pub fn viewport_accepts_pointer(over_ui: bool) -> bool {
    !over_ui
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushShape {
    Cube,
    Sphere,
}

/// The cells one click touches around its center.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brush {
    /// 0 is a single cell, 1 a 3×3×3 cube, 2 a 5×5×5 one...
    pub radius: u32,
    pub shape: BrushShape,
}

impl Default for Brush {
    fn default() -> Self {
        Brush {
            radius: 0,
            shape: BrushShape::Cube,
        }
    }
}

/// Largest brush radius offered.
pub const MAX_RADIUS: u32 = 8;

/// Axes to mirror across, through the middle of the build.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Symmetry {
    pub x: bool,
    pub y: bool,
    pub z: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ToolOptions {
    pub brush: Brush,
    pub symmetry: Symmetry,
}

/// The middle of `bounds` in cell coordinates (a half when the box has an
/// even width): the point symmetry mirrors across.
pub fn mirror_center(bounds: Option<IBox>) -> Vec3 {
    bounds.map_or(Vec3::ZERO, |b| (b.min.as_vec3() + b.max.as_vec3()) / 2.0)
}

/// The cells of `brush` around `center`.
pub fn brush_cells(center: IVec3, brush: Brush) -> Vec<IVec3> {
    let r = brush.radius.min(MAX_RADIUS) as i32;
    let mut out = Vec::new();
    for dy in -r..=r {
        for dz in -r..=r {
            for dx in -r..=r {
                let d = IVec3::new(dx, dy, dz);
                if brush.shape == BrushShape::Cube || d.length_squared() <= r * r {
                    out.push(center + d);
                }
            }
        }
    }
    out
}

/// `cells` plus their mirror images through `center` across the enabled
/// axes, without repeats (cells on an axis mirror onto themselves).
pub fn mirror_cells(cells: &[IVec3], center: Vec3, sym: Symmetry) -> Vec<IVec3> {
    let mut out = cells.to_vec();
    let axes = [(sym.x, 0), (sym.y, 1), (sym.z, 2)];
    for (_, a) in axes.into_iter().filter(|&(on, _)| on) {
        let mirrored: Vec<IVec3> = out
            .iter()
            .map(|&p| {
                let mut q = p;
                q[a] = (2.0 * center[a] - p[a] as f32).round() as i32;
                q
            })
            .collect();
        out.extend(mirrored);
    }
    out.sort_by_key(|p| (p.y, p.z, p.x));
    out.dedup();
    out
}

pub enum ToolAction {
    Nothing,
    Edit(WorldEdit),
    SetActive(BlockId),
}

/// Live cell edits with the first layer state and the latest block at each cell.
pub struct StrokeSession {
    kind: EditKind,
    blocks: HashMap<IVec3, BlockId>,
    originals: Vec<WorldChange>,
    entities: HashSet<IVec3>,
}

impl StrokeSession {
    pub fn new(kind: EditKind) -> Self {
        Self {
            kind,
            blocks: HashMap::new(),
            originals: Vec::new(),
            entities: HashSet::new(),
        }
    }

    /// Applies one sample now and returns the cells that need remeshing.
    pub fn apply(&mut self, world: &mut EditedWorld, targets: &[(IVec3, BlockId)]) -> Vec<IVec3> {
        let edit = world.plan_set(self.kind.clone(), targets);
        world.apply(&edit);
        let mut changed = Vec::new();
        for change in edit.changes {
            match change {
                WorldChange::Cell { pos, after, .. } => {
                    changed.push(pos);
                    if self.blocks.insert(pos, after).is_none() {
                        self.originals.push(change);
                    }
                }
                WorldChange::Entity { pos, .. } if self.entities.insert(pos) => {
                    self.originals.push(change);
                }
                _ => {}
            }
        }
        changed
    }

    /// Returns an already-applied edit for `WorldEditStack::push_applied`.
    pub fn finish(mut self) -> WorldEdit {
        for change in &mut self.originals {
            if let WorldChange::Cell { pos, after, .. } = change {
                *after = self.blocks[pos];
            }
        }
        WorldEdit {
            kind: self.kind,
            changes: self.originals,
        }
    }
}

/// Plane through the first hit face, oriented out of the hit cell.
#[derive(Clone, Copy)]
pub struct PlaneLock {
    pub origin: IVec3,
    pub normal: IVec3,
}

impl PlaneLock {
    pub fn from_hit(hit: Hit) -> Self {
        Self {
            origin: hit.cell,
            normal: FACE_DIRS[hit.face as usize],
        }
    }

    /// Returns the cell on the inside of the face plane intersected by the ray.
    pub fn project(self, origin: Vec3, dir: Vec3) -> Option<IVec3> {
        let normal = self.normal.as_vec3();
        let denominator = dir.dot(normal);
        if denominator.abs() < 1e-6 {
            return None;
        }
        let face_origin = (self.origin + self.normal.max(IVec3::ZERO)).as_vec3();
        let t = (face_origin - origin).dot(normal) / denominator;
        let projected = origin + dir * t;
        if t < 0.0 || !projected.is_finite() {
            return None;
        }
        let axis = self.normal.abs().dot(IVec3::new(0, 1, 2)) as usize;
        let mut cell = projected.floor().as_ivec3();
        cell[axis] = self.origin[axis];
        Some(cell)
    }
}

/// Inclusive 26-connected line using integer Bresenham error accumulators.
pub fn bresenham_3d(a: IVec3, b: IVec3) -> impl Iterator<Item = IVec3> {
    let mut cell = a.as_i64vec3();
    let delta = b.as_i64vec3() - cell;
    let step = delta.signum();
    let delta = delta.abs();
    let major = delta.max_element();
    let mut error = glam::I64Vec3::splat(major / 2);
    (0..=major).map(move |_| {
        let point = cell.as_ivec3();
        error += delta;
        for axis in 0..3 {
            if error[axis] >= major {
                cell[axis] += step[axis];
                error[axis] -= major;
            }
        }
        point
    })
}

pub const MAX_FILL_CELLS: usize = 65_536;

/// Face-connected cells of the same block, optionally confined to the layer
/// through `start` parallel to the given hit face.
pub fn flood_fill_cells(
    world: &EditedWorld,
    start: IVec3,
    face_plane: Option<u8>,
    max_cells: usize,
) -> Vec<IVec3> {
    let block = world.get(start);
    if block.is_air() || !in_height(start) || max_cells == 0 {
        return Vec::new();
    }
    let normal = face_plane.map_or(IVec3::ZERO, |face| FACE_DIRS[face as usize]);
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut cells = Vec::new();
    while let Some(cell) = queue.pop_front() {
        cells.push(cell);
        if cells.len() == max_cells {
            break;
        }
        for offset in FACE_DIRS.into_iter().filter(|d| d.dot(normal) == 0) {
            let next = cell.saturating_add(offset);
            if in_height(next) && seen.insert(next) && world.get(next) == block {
                queue.push_back(next);
            }
        }
    }
    cells
}

/// Brush footprint shared by the stroke and the ghost. Each mirrored cell
/// enters the set once even where adjacent samples overlap.
pub fn brush_footprint(
    centers: impl IntoIterator<Item = IVec3>,
    opts: ToolOptions,
    center: Vec3,
) -> Vec<IVec3> {
    let mut seen = HashSet::new();
    let mut cells = Vec::new();
    let offsets = brush_cells(IVec3::ZERO, opts.brush);
    for at in centers {
        for &offset in &offsets {
            let cell = at.saturating_add(offset);
            if seen.insert(cell) {
                cells.push(cell);
            }
        }
    }
    let mut cells = mirror_cells(&cells, center, opts.symmetry);
    cells.retain(|&p| in_height(p));
    cells
}

pub fn brush_targets(
    tool: Tool,
    active: BlockId,
    world: &EditedWorld,
    cells: impl IntoIterator<Item = IVec3>,
) -> Vec<(IVec3, BlockId)> {
    let block = if tool == Tool::Remove {
        BlockId::AIR
    } else {
        active
    };
    if tool != Tool::Remove && block.is_air() {
        return Vec::new();
    }
    cells
        .into_iter()
        .filter(|&pos| {
            let old = world.get(pos);
            old != block
                && (tool != Tool::Place || old.is_air())
                && (tool != Tool::Paint || !old.is_air())
        })
        .map(|pos| (pos, block))
        .collect()
}

/// What clicking `hit` with `tool` does; `active` is the block to place or
/// paint with and `center` the point symmetry mirrors across.
pub fn apply_tool(
    tool: Tool,
    hit: Hit,
    active: BlockId,
    world: &EditedWorld,
    opts: &ToolOptions,
    center: Vec3,
) -> ToolAction {
    let e = if let Some(kind) = tool.brush_kind() {
        let cells = brush_footprint([tool.brush_center(hit)], *opts, center);
        world.plan_set(kind, &brush_targets(tool, active, world, cells))
    } else if tool == Tool::Eyedropper {
        return ToolAction::SetActive(world.get(hit.cell));
    } else if tool == Tool::FloodFill && !active.is_air() && active != world.get(hit.cell) {
        flood_fill_edit(world, hit, active, false)
    } else {
        return ToolAction::Nothing;
    };
    if e.changes.is_empty() {
        ToolAction::Nothing
    } else {
        ToolAction::Edit(e)
    }
}

pub fn flood_fill_edit(world: &EditedWorld, hit: Hit, active: BlockId, planar: bool) -> WorldEdit {
    let cells = flood_fill_cells(world, hit.cell, planar.then_some(hit.face), MAX_FILL_CELLS);
    let targets: Vec<_> = cells.into_iter().map(|p| (p, active)).collect();
    world.plan_set(EditKind::Paint, &targets)
}

/// The cells to outline under the cursor: where Place would put the new
/// block, the hit cell for the other tools, each with its mirror images.
pub fn outline_cells(tool: Tool, hit: Hit, center: Vec3, symmetry: Symmetry) -> Vec<IVec3> {
    let at = match tool {
        Tool::Orbit => return Vec::new(),
        Tool::Select | Tool::Eyedropper | Tool::Path | Tool::FloodFill => return vec![hit.cell],
        Tool::Paste => return vec![neighbor(hit.cell, hit.face)],
        Tool::Place => neighbor(hit.cell, hit.face),
        Tool::Paint | Tool::Remove => hit.cell,
    };
    let mut cells = mirror_cells(&[at], center, symmetry);
    cells.retain(|&p| in_height(p));
    cells
}

/// Two opposite corners of a box of cells; both are inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub a: IVec3,
    pub b: IVec3,
}

impl Selection {
    pub fn min(&self) -> IVec3 {
        self.a.min(self.b)
    }

    /// The last cell of the box (inclusive).
    pub fn max(&self) -> IVec3 {
        self.a.max(self.b)
    }

    pub fn len(&self) -> u64 {
        let d = self.max().as_i64vec3() - self.min().as_i64vec3() + 1;
        (d.x as u64)
            .saturating_mul(d.y as u64)
            .saturating_mul(d.z as u64)
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// The box cut to the buildable heights; `None` when it lies above or
    /// below them.
    pub fn to_box(&self) -> Option<IBox> {
        let (mut lo, mut hi) = (self.min(), self.max());
        lo.y = lo.y.max(Y_MIN);
        hi.y = hi.y.min(Y_MAX);
        (lo.y <= hi.y).then(|| IBox::new(lo, hi))
    }

    pub fn cells(&self) -> impl Iterator<Item = IVec3> {
        let (lo, hi) = (self.min(), self.max());
        (lo.y..=hi.y).flat_map(move |y| {
            (lo.z..=hi.z).flat_map(move |z| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
        })
    }
}

/// Which cell of a saved selection is the template's anchor (the point
/// that lands on the target when it is pasted).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// The lowest corner of the box.
    MinCorner,
    /// The middle of the footprint at the lowest layer: the natural spot
    /// for a building.
    BottomCenter,
    /// A world cell; it may lie outside the box.
    Cell(IVec3),
}

impl Anchor {
    /// The anchor as a world position for a template cut from `b`.
    pub fn position(self, b: &IBox) -> IVec3 {
        match self {
            Anchor::MinCorner => b.min,
            Anchor::BottomCenter => IVec3::new(
                b.min.x + (b.max.x - b.min.x) / 2,
                b.min.y,
                b.min.z + (b.max.z - b.min.z) / 2,
            ),
            Anchor::Cell(p) => p,
        }
    }
}

/// The blocks of the selection (with the hand edits) as a reusable
/// template. `None` when the selection lies above or below the buildable
/// heights.
pub fn selection_to_template(
    sel: Selection,
    world: &EditedWorld,
    anchor: Anchor,
) -> Option<Template> {
    let b = sel.to_box()?;
    Some(world.materialize().copy_region(b, anchor.position(&b)))
}

/// Move the selected blocks or transform them around the center of their
/// footprint. A half-cell difference is rounded toward the original minimum.
pub fn transform_selection(
    sel: Selection,
    world: &EditedWorld,
    offset: IVec3,
    orient: Orient,
    clone: bool,
) -> Option<(WorldEdit, Selection)> {
    let source = sel.to_box()?;
    let checked = |p: glam::I64Vec3| (p == p.as_ivec3().as_i64vec3()).then(|| p.as_ivec3());
    let template = world.materialize().copy_region(source, source.min);
    let rotated = template.placed_bounds(IVec3::ZERO, orient);
    let old_span = source.max.as_i64vec3() - source.min.as_i64vec3();
    let new_span = rotated.max.as_i64vec3() - rotated.min.as_i64vec3();
    let target_min =
        checked(source.min.as_i64vec3() + (old_span - new_span) / 2 + offset.as_i64vec3())?;
    let at = checked(target_min.as_i64vec3() - rotated.min.as_i64vec3())?;
    let target_max = checked(at.as_i64vec3() + rotated.max.as_i64vec3())?;
    let dest = IBox::new(target_min, target_max);
    if !in_height(dest.min)
        || !in_height(dest.max)
        || (clone && source.intersect(&dest).is_some())
        || (offset == IVec3::ZERO && orient.is_identity())
    {
        return None;
    }
    let (edit, _) = crate::world_ops::op_edit(world, |w| {
        // Clearing existing destination entities also handles a replacement
        // whose old and new block states happen to be identical.
        let entities: Vec<_> = w
            .entities(Some(&dest))
            .into_iter()
            .map(|(pos, _)| pos)
            .collect();
        for pos in entities {
            if clone {
                let d = pos - at;
                let (x, z) = orient.unoffset(d.x, d.z);
                let from = source.min + IVec3::new(x, d.y, z);
                if template.cells().get(from).is_air() {
                    continue;
                }
            }
            w.set(pos, BlockId::AIR);
        }
        if !clone {
            w.clear_box(source);
        }
        let mode = if clone {
            PasteMode::IgnoreAir
        } else {
            PasteMode::Replace
        };
        Ok(w.paste(&template, at, orient, mode))
    })
    .ok()?;
    Some((
        edit,
        Selection {
            a: dest.min,
            b: dest.max,
        },
    ))
}

/// Every cell of the selection becomes an edit of `block` (air included).
pub fn fill_selection(sel: Selection, block: BlockId, world: &EditedWorld) -> WorldEdit {
    match sel.to_box() {
        Some(b) => world.plan_fill(EditKind::Region, b, block),
        None => WorldEdit {
            kind: EditKind::Region,
            changes: Vec::new(),
        },
    }
}

/// Cells of the selection showing `from` become `to`.
pub fn replace_in_selection(
    sel: Selection,
    from: BlockId,
    to: BlockId,
    world: &EditedWorld,
) -> WorldEdit {
    match sel.to_box() {
        Some(b) => world.plan_replace(Some(b), from, to),
        None => WorldEdit {
            kind: EditKind::Replace {
                from: from.name().to_string(),
                to: to.name().to_string(),
            },
            changes: Vec::new(),
        },
    }
}

/// Hollows the box: the inside becomes air, the outer shell stays. A box
/// at most two cells thick in some direction has no inside, so it is
/// left as it is.
pub fn hollow_selection(sel: Selection, world: &EditedWorld) -> WorldEdit {
    let (lo, hi) = (sel.min(), sel.max());
    let thin = (hi - lo).cmplt(IVec3::splat(2)).any();
    let inner = Selection {
        a: lo + 1,
        b: hi - 1,
    };
    match inner.to_box() {
        Some(b) if !thin => world.plan_fill(EditKind::Region, b, BlockId::AIR),
        _ => WorldEdit {
            kind: EditKind::Region,
            changes: Vec::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_block_orientation_rotates_facing_axis_and_half() {
        let mut stairs = id("oak_stairs[facing=north,half=bottom]");
        for facing in ["east", "south", "west", "north"] {
            stairs = cycle_block_orientation(stairs, false).unwrap();
            assert!(stairs.name().contains(&format!("facing={facing}")));
        }
        let top = cycle_block_orientation(stairs, true).unwrap();
        assert!(top.name().contains("half=top"));
        assert_eq!(cycle_block_orientation(top, true), Some(stairs));
        let mut log = id("oak_log[axis=y]");
        for axis in ["x", "z", "y"] {
            log = cycle_block_orientation(log, false).unwrap();
            assert!(log.name().contains(&format!("axis={axis}")));
        }
        assert_eq!(cycle_block_orientation(id("stone"), false), None);
        assert_eq!(cycle_block_orientation(id("stone"), true), None);
    }

    #[test]
    fn control_node_insert_drag_and_delete_preserve_curve_order() {
        let mut nodes = vec![IVec3::ZERO, IVec3::X * 4, IVec3::X * 8];
        edit_control_node(&mut nodes, NodeEdit::Insert(0));
        assert_eq!(
            nodes,
            [IVec3::ZERO, IVec3::X * 2, IVec3::X * 4, IVec3::X * 8]
        );
        edit_control_node(&mut nodes, NodeEdit::Move(1, IVec3::Y));
        edit_control_node(&mut nodes, NodeEdit::Delete(2));
        assert_eq!(nodes, [IVec3::ZERO, IVec3::Y, IVec3::X * 8]);
    }

    #[test]
    fn selection_clone_and_rotate_90_preserve_blocks_and_entities() {
        let mut base = World::new();
        let stairs = id("oak_stairs[facing=north,half=bottom]");
        base.set(IVec3::ZERO, stairs);
        base.set(IVec3::X, id("oak_sign[rotation=0]"));
        let nbt = cantera_world::sign(&["shop"], false, "black", false, 4000).unwrap();
        base.set_entity(IVec3::X, nbt.clone());
        let mut world = EditedWorld::new(Arc::new(base));
        let sel = Selection {
            a: IVec3::ZERO,
            b: IVec3::X,
        };
        let offset = IVec3::X * 4;
        let (edit, bounds) = transform_selection(
            sel,
            &world,
            offset,
            cantera_world::Orient::turned(90).unwrap(),
            true,
        )
        .unwrap();
        let mut history = cantera_world::WorldEditStack::new(1 << 20);
        history.push(&mut world, edit);
        assert_eq!(world.get(IVec3::ZERO), stairs);
        assert_eq!(world.entity(IVec3::X), Some(&nbt));
        assert_eq!(bounds.b, offset + IVec3::Z);
        assert!(world.get(offset).name().contains("facing=east"));
        assert!(world.get(bounds.b).name().contains("rotation=4"));
        assert_eq!(world.entity(bounds.b), Some(&nbt));
        history.undo(&mut world);
        assert!(world.get(bounds.b).is_air());
        assert!(world.entity(bounds.b).is_none());
        assert_eq!(world.entity(IVec3::X), Some(&nbt));
    }

    #[test]
    fn floating_ui_blocks_viewport_clicks() {
        assert!(!viewport_accepts_pointer(true));
        assert!(viewport_accepts_pointer(false));
    }
    use cantera_world::{World, WorldChange};
    use std::sync::Arc;

    fn id(name: &str) -> BlockId {
        BlockId::parse(name).unwrap()
    }

    /// Bottom layer of a 3³ box is stone, the rest air.
    fn world() -> EditedWorld {
        let mut w = World::new();
        for z in 0..3 {
            for x in 0..3 {
                w.set(IVec3::new(x, 0, z), id("minecraft:stone"));
            }
        }
        EditedWorld::new(Arc::new(w))
    }

    /// The center of the 3³ box, as a cached mirror center would be.
    const CENTER: Vec3 = Vec3::new(1.0, 1.0, 1.0);

    /// Every edited cell with its new block, Box changes expanded, in
    /// (y, z, x) order.
    fn cells_of_edit(e: &WorldEdit) -> Vec<(IVec3, BlockId)> {
        let mut out = Vec::new();
        for c in &e.changes {
            match *c {
                WorldChange::Entity { .. } => {}
                WorldChange::Cell { pos, after, .. } => out.push((pos, after)),
                WorldChange::Box { region, after, .. } => {
                    for y in region.min.y..=region.max.y {
                        for z in region.min.z..=region.max.z {
                            for x in region.min.x..=region.max.x {
                                out.push((IVec3::new(x, y, z), after));
                            }
                        }
                    }
                }
            }
        }
        out.sort_by_key(|(p, _)| (p.y, p.z, p.x));
        out
    }

    fn changes(a: ToolAction) -> Vec<(IVec3, BlockId)> {
        match a {
            ToolAction::Edit(e) => cells_of_edit(&e),
            _ => panic!("expected an edit"),
        }
    }

    fn click(tool: Tool, hit: Hit, active: BlockId, w: &EditedWorld) -> ToolAction {
        apply_tool(tool, hit, active, w, &ToolOptions::default(), CENTER)
    }

    const TOP: Hit = Hit {
        cell: IVec3::new(1, 0, 1),
        face: 2,
    };

    #[test]
    fn place_goes_on_the_hit_face() {
        let w = world();
        let dirt = id("minecraft:dirt");
        assert_eq!(
            changes(click(Tool::Place, TOP, dirt, &w)),
            [(IVec3::new(1, 1, 1), dirt)]
        );
    }

    #[test]
    fn place_beside_the_build_works() {
        // No grid edge any more: the side of the box is open space.
        let w = world();
        let side = Hit {
            cell: IVec3::new(2, 0, 1),
            face: 0,
        };
        let dirt = id("minecraft:dirt");
        assert_eq!(
            changes(click(Tool::Place, side, dirt, &w)),
            [(IVec3::new(3, 0, 1), dirt)]
        );
        assert!(
            matches!(
                click(Tool::Place, TOP, BlockId::AIR, &w),
                ToolAction::Nothing
            ),
            "placing air"
        );
    }

    #[test]
    fn place_outside_y_range_is_noop() {
        let mut base = World::new();
        base.set(IVec3::new(0, Y_MAX, 0), id("minecraft:stone"));
        base.set(IVec3::new(0, Y_MIN, 0), id("minecraft:stone"));
        let w = EditedWorld::new(Arc::new(base));
        let dirt = id("minecraft:dirt");
        let above = Hit {
            cell: IVec3::new(0, Y_MAX, 0),
            face: 2,
        };
        let below = Hit {
            cell: IVec3::new(0, Y_MIN, 0),
            face: 3,
        };
        for hit in [above, below] {
            assert!(
                matches!(click(Tool::Place, hit, dirt, &w), ToolAction::Nothing),
                "{hit:?}"
            );
            assert!(outline_cells(Tool::Place, hit, CENTER, Symmetry::default()).is_empty());
        }
        // A brush reaching past the top keeps only the cells inside.
        let o = opts(1, BrushShape::Cube, Symmetry::default());
        let side = Hit {
            cell: IVec3::new(0, Y_MAX, 0),
            face: 0,
        };
        let cells = changes(apply_tool(Tool::Place, side, dirt, &w, &o, CENTER));
        assert_eq!(
            cells.len(),
            17,
            "two of the three layers, less the hit stone"
        );
        assert!(cells.iter().all(|(p, _)| p.y <= Y_MAX));
    }

    #[test]
    fn remove_sets_air() {
        let w = world();
        assert_eq!(
            changes(click(Tool::Remove, TOP, BlockId::AIR, &w)),
            [(TOP.cell, BlockId::AIR)]
        );
    }

    #[test]
    fn paint_changes_hit_cell() {
        let w = world();
        let dirt = id("minecraft:dirt");
        assert_eq!(
            changes(click(Tool::Paint, TOP, dirt, &w)),
            [(TOP.cell, dirt)]
        );
    }

    #[test]
    fn paint_with_same_block_is_nothing() {
        let w = world();
        assert!(matches!(
            click(Tool::Paint, TOP, id("minecraft:stone"), &w),
            ToolAction::Nothing
        ));
    }

    #[test]
    fn eyedropper_sets_active() {
        let w = world();
        assert!(matches!(
            click(Tool::Eyedropper, TOP, BlockId::AIR, &w),
            ToolAction::SetActive(b) if b == id("minecraft:stone")
        ));
    }

    #[test]
    fn place_outlines_the_new_cell() {
        let one = |tool| {
            outline_cells(tool, TOP, CENTER, Symmetry::default())
                .first()
                .copied()
        };
        assert_eq!(one(Tool::Place), Some(IVec3::new(1, 1, 1)));
        assert_eq!(one(Tool::Paint), Some(TOP.cell));
        assert_eq!(one(Tool::Remove), Some(TOP.cell));
        assert_eq!(one(Tool::Orbit), None);
    }

    #[test]
    fn orbit_does_nothing() {
        let w = world();
        assert!(matches!(
            click(Tool::Orbit, TOP, id("minecraft:stone"), &w),
            ToolAction::Nothing
        ));
    }

    fn opts(radius: u32, shape: BrushShape, symmetry: Symmetry) -> ToolOptions {
        ToolOptions {
            brush: Brush { radius, shape },
            symmetry,
        }
    }

    fn positions(a: ToolAction) -> Vec<IVec3> {
        changes(a).into_iter().map(|c| c.0).collect()
    }

    #[test]
    fn cube_and_sphere_brushes() {
        let c = IVec3::splat(-4);
        let cube = |r| Brush {
            radius: r,
            shape: BrushShape::Cube,
        };
        assert_eq!(brush_cells(c, cube(0)), [c]);
        assert_eq!(brush_cells(c, cube(1)).len(), 27);
        assert_eq!(brush_cells(c, cube(2)).len(), 125);
        let sphere = Brush {
            radius: 1,
            shape: BrushShape::Sphere,
        };
        // The center and its six face neighbors.
        assert_eq!(brush_cells(c, sphere).len(), 7);
        let huge = Brush {
            radius: 1000,
            shape: BrushShape::Cube,
        };
        assert_eq!(brush_cells(c, huge).len(), 17 * 17 * 17, "capped radius");
    }

    #[test]
    fn mirror_across_one_and_two_axes() {
        // The middle of a 5-wide box from 0 to 4.
        let center = Vec3::new(2.0, 1.5, 2.0);
        let p = IVec3::new(1, 0, 1);
        let x = Symmetry {
            x: true,
            ..Symmetry::default()
        };
        assert_eq!(mirror_cells(&[p], center, x), [p, IVec3::new(3, 0, 1)]);
        let xz = Symmetry {
            x: true,
            z: true,
            ..Symmetry::default()
        };
        let all = mirror_cells(&[p], center, xz);
        assert_eq!(all.len(), 4);
        for q in [(1, 0, 1), (3, 0, 1), (1, 0, 3), (3, 0, 3)] {
            assert!(all.contains(&IVec3::new(q.0, q.1, q.2)), "{q:?}");
        }
        // z = 2 is the middle: mirroring in z changes nothing there.
        let on_axis = IVec3::new(1, 0, 2);
        assert_eq!(mirror_cells(&[on_axis], center, xz).len(), 2);
        // An even width mirrors between two cells: y 0 <-> 3 around 1.5.
        let y = Symmetry {
            y: true,
            ..Symmetry::default()
        };
        assert_eq!(mirror_cells(&[p], center, y), [p, IVec3::new(1, 3, 1)]);
    }

    #[test]
    fn a_cell_on_the_axis_is_not_doubled() {
        let center = Vec3::splat(2.0);
        let sym = Symmetry {
            x: true,
            y: true,
            z: true,
        };
        assert_eq!(mirror_cells(&[IVec3::splat(2)], center, sym).len(), 1);
        assert_eq!(mirror_cells(&[IVec3::ZERO], center, sym).len(), 8);
        let none = mirror_cells(&[IVec3::ZERO], center, Symmetry::default());
        assert_eq!(none, [IVec3::ZERO]);
    }

    #[test]
    fn mirror_about_build_center() {
        let bounds = IBox::new(IVec3::splat(-10), IVec3::splat(10));
        let center = mirror_center(Some(bounds));
        assert_eq!(center, Vec3::ZERO);
        let x = Symmetry {
            x: true,
            ..Symmetry::default()
        };
        assert_eq!(
            mirror_cells(&[IVec3::new(3, 5, 7)], center, x),
            [IVec3::new(-3, 5, 7), IVec3::new(3, 5, 7)]
        );
        let even = IBox::new(IVec3::ZERO, IVec3::new(3, 0, 0));
        assert_eq!(mirror_center(Some(even)).x, 1.5);
        assert_eq!(mirror_center(None), Vec3::ZERO, "an empty world");
    }

    #[test]
    fn place_with_a_brush_only_fills_air() {
        let w = world();
        let dirt = id("minecraft:dirt");
        let o = opts(1, BrushShape::Cube, Symmetry::default());
        // Around (1,1,1): the layer y=0 is stone, y=1 and y=2 are air.
        let cells = positions(apply_tool(Tool::Place, TOP, dirt, &w, &o, CENTER));
        assert_eq!(cells.len(), 18);
        assert!(cells.iter().all(|c| c.y >= 1));
    }

    #[test]
    fn paint_with_a_brush_skips_air() {
        let w = world();
        let dirt = id("minecraft:dirt");
        let o = opts(1, BrushShape::Cube, Symmetry::default());
        let cells = positions(apply_tool(Tool::Paint, TOP, dirt, &w, &o, CENTER));
        assert_eq!(cells.len(), 9, "only the stone layer");
        assert!(cells.iter().all(|c| c.y == 0));
    }

    #[test]
    fn remove_with_symmetry_clears_both_sides() {
        let w = world();
        let sym = Symmetry {
            x: true,
            ..Symmetry::default()
        };
        let hit = Hit {
            cell: IVec3::new(0, 0, 1),
            face: 2,
        };
        let o = opts(0, BrushShape::Cube, sym);
        let cells = positions(apply_tool(Tool::Remove, hit, BlockId::AIR, &w, &o, CENTER));
        assert_eq!(cells, [IVec3::new(0, 0, 1), IVec3::new(2, 0, 1)]);
    }

    #[test]
    fn outlines_show_the_mirror_images() {
        let sym = Symmetry {
            x: true,
            ..Symmetry::default()
        };
        let hit = Hit {
            cell: IVec3::new(0, 0, 1),
            face: 2,
        };
        let cells = outline_cells(Tool::Paint, hit, CENTER, sym);
        assert_eq!(cells, [IVec3::new(0, 0, 1), IVec3::new(2, 0, 1)]);
        assert!(outline_cells(Tool::Orbit, hit, CENTER, sym).is_empty());
        // Select outlines only the hit cell, never mirrored.
        assert_eq!(outline_cells(Tool::Select, hit, CENTER, sym), [hit.cell]);
    }

    #[test]
    fn selection_box_is_order_independent() {
        let s = Selection {
            a: IVec3::new(2, 0, 3),
            b: IVec3::new(0, -1, 1),
        };
        assert_eq!(
            (s.min(), s.max()),
            (IVec3::new(0, -1, 1), IVec3::new(2, 0, 3))
        );
        assert_eq!(s.len(), 3 * 2 * 3);
        assert_eq!(s.cells().count() as u64, s.len());
        let wide = Selection {
            a: IVec3::splat(-1_000_000),
            b: IVec3::splat(1_000_000),
        };
        assert_eq!(wide.len(), 2_000_001u64.pow(3), "no overflow");
    }

    #[test]
    fn selection_is_cut_to_the_build_heights() {
        let s = Selection {
            a: IVec3::new(-5, -100, 2),
            b: IVec3::new(9, 400, 3),
        };
        assert_eq!(
            s.to_box(),
            Some(IBox::new(IVec3::new(-5, Y_MIN, 2), IVec3::new(9, Y_MAX, 3)))
        );
        let above = Selection {
            a: IVec3::new(0, 320, 0),
            b: IVec3::new(1, 330, 1),
        };
        assert_eq!(above.to_box(), None);
    }

    #[test]
    fn fill_writes_every_cell_once() {
        let mut w = world();
        let dirt = id("minecraft:dirt");
        let sel = Selection {
            a: IVec3::ZERO,
            b: IVec3::new(2, 1, 0),
        };
        let e = fill_selection(sel, dirt, &w);
        assert_eq!(cells_of_edit(&e).len(), 6);
        assert!(matches!(e.kind, EditKind::Region));
        w.apply(&e);
        assert!(sel.cells().all(|p| w.get(p) == dirt));
        assert!(fill_selection(sel, dirt, &w).changes.is_empty());
        // A selection far below the build heights does nothing.
        let deep = Selection {
            a: IVec3::splat(-500),
            b: IVec3::splat(-400),
        };
        assert!(fill_selection(deep, dirt, &w).changes.is_empty());
    }

    #[test]
    fn filling_with_air_clears() {
        let mut w = world();
        let all = Selection {
            a: IVec3::ZERO,
            b: IVec3::splat(2),
        };
        let e = fill_selection(all, BlockId::AIR, &w);
        w.apply(&e);
        assert!(all.cells().all(|p| w.get(p).is_air()));
    }

    #[test]
    fn replace_in_selection_only_touches_the_source_block() {
        let w = world();
        let (stone, dirt) = (id("minecraft:stone"), id("minecraft:dirt"));
        let sel = Selection {
            a: IVec3::ZERO,
            b: IVec3::new(1, 2, 1),
        };
        let e = replace_in_selection(sel, stone, dirt, &w);
        // Stone cells inside the box: the 2×2 of layer 0.
        assert_eq!(cells_of_edit(&e).len(), 4);
        assert!(replace_in_selection(sel, dirt, stone, &w)
            .changes
            .is_empty());
    }

    #[test]
    fn hollow_keeps_the_shell() {
        let mut base = World::new();
        for p in (Selection {
            a: IVec3::ZERO,
            b: IVec3::splat(3),
        })
        .cells()
        {
            base.set(p, id("minecraft:stone"));
        }
        let mut w = EditedWorld::new(Arc::new(base));
        let all = Selection {
            a: IVec3::ZERO,
            b: IVec3::splat(3),
        };
        let e = hollow_selection(all, &w);
        let cells = cells_of_edit(&e);
        assert_eq!(cells.len(), 8, "the 2×2×2 inside of a 4×4×4 box");
        assert!(cells.iter().all(|(_, b)| b.is_air()));
        w.apply(&e);
        assert!(w.get(IVec3::ZERO) == id("minecraft:stone"));
        assert!(w.get(IVec3::ONE).is_air());
        let thin = Selection {
            a: IVec3::ZERO,
            b: IVec3::new(3, 1, 3),
        };
        assert!(hollow_selection(thin, &w).changes.is_empty());
    }

    fn stone_world() -> EditedWorld {
        let mut w = cantera_world::World::new();
        w.set(IVec3::new(2, 0, 3), BlockId::intern("minecraft:stone"));
        w.set(IVec3::new(3, 1, 3), BlockId::intern("minecraft:oak_planks"));
        w.set(IVec3::new(40, 0, 40), BlockId::intern("minecraft:dirt"));
        EditedWorld::new(std::sync::Arc::new(w))
    }

    #[test]
    fn selection_template_has_selection_bounds() {
        let world = stone_world();
        let sel = Selection {
            a: IVec3::new(4, 2, 5),
            b: IVec3::new(0, 0, 0),
        };
        let t = selection_to_template(sel, &world, Anchor::MinCorner).unwrap();
        assert_eq!(t.bounds(), IBox::new(IVec3::ZERO, IVec3::new(4, 2, 5)));
        assert_eq!(t.anchor(), IVec3::ZERO);
        assert_eq!(t.block_count(), 2, "the dirt outside is left out");
    }

    #[test]
    fn selection_template_includes_hand_edits() {
        let mut world = stone_world();
        let e = world.plan_fill(
            EditKind::Region,
            IBox::new(IVec3::new(1, 0, 1), IVec3::new(1, 0, 1)),
            BlockId::intern("minecraft:gold_block"),
        );
        world.apply(&e);
        let sel = Selection {
            a: IVec3::ZERO,
            b: IVec3::new(4, 2, 5),
        };
        let t = selection_to_template(sel, &world, Anchor::MinCorner).unwrap();
        assert_eq!(t.block_count(), 3);
    }

    #[test]
    fn anchor_bottom_center_is_inside_footprint() {
        let world = stone_world();
        for (a, b) in [
            (IVec3::new(0, 5, 0), IVec3::new(8, 9, 6)),
            (IVec3::new(-3, -2, -3), IVec3::new(-3, 0, -3)),
            (IVec3::new(-7, 0, 1), IVec3::new(-2, 3, 2)),
        ] {
            let sel = Selection { a, b };
            let t = selection_to_template(sel, &world, Anchor::BottomCenter).unwrap();
            let (lo, hi, at) = (sel.min(), sel.max(), t.anchor());
            assert_eq!(at.y, lo.y.max(Y_MIN));
            assert!(
                (lo.x..=hi.x).contains(&at.x) && (lo.z..=hi.z).contains(&at.z),
                "{at}"
            );
        }
        let t = selection_to_template(
            Selection {
                a: IVec3::ZERO,
                b: IVec3::new(8, 1, 6),
            },
            &world,
            Anchor::BottomCenter,
        )
        .unwrap();
        assert_eq!(t.anchor(), IVec3::new(4, 0, 3));
        let t = selection_to_template(
            Selection {
                a: IVec3::ZERO,
                b: IVec3::new(8, 1, 6),
            },
            &world,
            Anchor::Cell(IVec3::new(9, 9, 9)),
        )
        .unwrap();
        assert_eq!(t.anchor(), IVec3::new(9, 9, 9));
    }

    #[test]
    fn selection_outside_buildable_height_returns_none() {
        let world = stone_world();
        for (y0, y1) in [(400, 500), (-200, -100)] {
            let sel = Selection {
                a: IVec3::new(0, y0, 0),
                b: IVec3::new(3, y1, 3),
            };
            assert!(selection_to_template(sel, &world, Anchor::MinCorner).is_none());
        }
    }

    #[test]
    fn template_roundtrip_through_litematic_equals_original_cells() {
        let world = stone_world();
        let sel = Selection {
            a: IVec3::new(0, 0, 0),
            b: IVec3::new(5, 3, 5),
        };
        let t = selection_to_template(sel, &world, Anchor::MinCorner).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mc = cantera_core::version::latest();
        for ext in ["litematic", "schem"] {
            let path = dir.path().join(format!("piece.{ext}"));
            t.cells()
                .save(&path, mc, Some(t.bounds()), &cantera_core::NoReport)
                .unwrap();
            let back = Template::load(&path, IVec3::ZERO).unwrap();
            assert_eq!(back.block_count(), t.block_count(), "{ext}");
            for p in sel.cells() {
                assert_eq!(
                    back.cells().get(p - t.bounds().min),
                    t.cells().get(p),
                    "{ext} {p}"
                );
            }
        }
    }

    #[test]
    fn stroke_session_consolidates_multi_drag_into_single_undo() {
        let mut w = world();
        let dirt = id("minecraft:dirt");
        let mut stroke = StrokeSession::new(EditKind::Place);
        let mut history = cantera_world::WorldEditStack::new(1 << 20);
        let cells: Vec<_> = (0..12).map(|x| IVec3::new(x, 1, 0)).collect();
        for &cell in &cells {
            stroke.apply(&mut w, &[(cell, dirt)]);
            assert_eq!(w.get(cell), dirt);
        }
        stroke.apply(&mut w, &[(cells[0], id("minecraft:stone"))]);
        assert!(history.next_undo().is_none());
        let edit = stroke.finish();
        assert_eq!(cells_of_edit(&edit).len(), 12);
        history.push_applied(edit);
        assert!(history.undo(&mut w));
        assert!(cells.iter().all(|&p| w.get(p).is_air()));
        assert!(!history.undo(&mut w));
        assert!(history.redo(&mut w));
        assert_eq!(w.get(cells[0]), id("minecraft:stone"));
        assert!(cells[1..].iter().all(|&p| w.get(p) == dirt));
    }

    #[test]
    fn plane_lock_projects_ray_onto_initial_face_plane() {
        let plane = PlaneLock::from_hit(TOP);
        let ray = Vec3::new(-0.1, 4.0, 2.5);
        assert_eq!(plane.project(ray, Vec3::NEG_Y), Some(IVec3::new(-1, 0, 2)));
        assert_eq!(plane.project(ray, Vec3::X), None);
        assert_eq!(plane.project(ray, Vec3::Y), None);
        let side = PlaneLock::from_hit(Hit {
            cell: IVec3::ZERO,
            face: 1,
        });
        assert_eq!(
            side.project(Vec3::new(-2.0, 3.5, -1.2), Vec3::X),
            Some(IVec3::new(0, 3, -2))
        );
    }

    #[test]
    fn bresenham_3d_is_6_or_26_connected_without_gaps_and_endpoints_match() {
        let a = IVec3::new(-2, 1, 3);
        for b in [
            a,
            IVec3::new(5, -2, 1),
            IVec3::new(0, 11, -4),
            IVec3::new(-4, 4, -12),
        ] {
            let line: Vec<_> = bresenham_3d(a, b).collect();
            assert_eq!(line.first(), Some(&a));
            assert_eq!(line.last(), Some(&b));
            assert_eq!(line.len(), (a - b).abs().max_element() as usize + 1);
            assert!(line
                .windows(2)
                .all(|p| (p[1] - p[0]).abs().max_element() == 1));
        }
    }

    #[test]
    fn flood_fill_respects_max_cells_plane_filter_and_ignores_air() {
        let mut w = world();
        let above = TOP.cell + IVec3::Y;
        let other = TOP.cell + IVec3::X;
        let edit = w.plan_set(
            EditKind::Paint,
            &[
                (above, id("minecraft:stone")),
                (other, id("minecraft:dirt")),
            ],
        );
        w.apply(&edit);
        assert_eq!(flood_fill_cells(&w, TOP.cell, None, 2).len(), 2);
        assert!(flood_fill_cells(&w, TOP.cell, None, 0).is_empty());
        let flat = flood_fill_cells(&w, TOP.cell, Some(TOP.face), 100);
        assert_eq!(flat.len(), 8);
        assert!(flat.iter().all(|p| p.y == TOP.cell.y));
        let volume = flood_fill_cells(&w, TOP.cell, None, 100);
        assert_eq!(volume.len(), 9);
        assert!(volume.contains(&above));
        assert!(!volume.contains(&other));
        assert!(flood_fill_cells(&w, IVec3::new(0, 1, 0), None, 100).is_empty());
    }
}

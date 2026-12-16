//! Slabs, stairs and glass from what sampling saw inside each cell: how much
//! of the cell the surface fills, which way it faces, and which cells only
//! translucent texels reached. Everything here only changes which block
//! stands in a cell that already holds one (or, for glass, in an air cell
//! the surface did not reach): a model never gets more blocks than without.

use crate::color::{linear_to_oklab, srgb8_to_linear};
use crate::grid::BlockGrid;
use crate::registry::BlockRegistry;
use crate::sample::{exposed, CellColor, SurfaceMap};
use crate::version;
use glam::{IVec3, UVec3, Vec3};
use std::collections::HashMap;

/// Half-cells of the lower and upper layers (bit = `x | y << 1 | z << 2`).
const LOWER: u8 = 0x33;
const UPPER: u8 = 0xCC;
/// A stair needs the surface to lean between about 18 and 72 degrees from
/// the vertical, and to have a clear horizontal direction.
const TILT: std::ops::RangeInclusive<f32> = 0.30..=0.95;
const MIN_HORIZONTAL: f32 = 0.30;
/// Below this the cell holds an edge or corner between faces, not a slope.
const MIN_COHERENCE: f32 = 0.9;

/// Half-cell mask and occupied volume, measured in 1/16-block voxels.
/// Overlapping boxes are counted only once.
pub fn coverage_from_shape(state: &str) -> (u8, u16) {
    let boxes = match crate::shape::shape_of(state) {
        crate::shape::Shape::Cube => return (u8::MAX, 4096),
        crate::shape::Shape::Boxes(boxes) => boxes,
        crate::shape::Shape::Cross => return (0, 0),
    };
    let mut mask = 0;
    let mut volume = 0;
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                if boxes.iter().any(|(lo, hi)| {
                    x >= lo[0] && x < hi[0] && y >= lo[1] && y < hi[1] && z >= lo[2] && z < hi[2]
                }) {
                    volume += 1;
                    mask |=
                        1 << (u32::from(x >= 8) | u32::from(y >= 8) << 1 | u32::from(z >= 8) << 2);
                }
            }
        }
    }
    (mask, volume)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    North,
    South,
    East,
    West,
}

impl Facing {
    fn name(self) -> &'static str {
        match self {
            Facing::North => "north",
            Facing::South => "south",
            Facing::East => "east",
            Facing::West => "west",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellShape {
    Full,
    SlabBottom,
    SlabTop,
    /// `facing` is the side of the tall back (uphill); `top` is an upside
    /// down stair, for surfaces that face down.
    Stairs {
        facing: Facing,
        top: bool,
    },
    Wall,
    Pane {
        axis: Axis,
    },
    Carpet,
    Trapdoor {
        half: Half,
        facing: Facing,
        open: bool,
    },
    Snow {
        layers: u8,
    },
    Fence,
    PressurePlate,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Bottom,
    Top,
}

impl CellShape {
    /// Construct the block state for this shape and a matching block id.
    pub fn state(&self, id: &str) -> Option<String> {
        let props = match *self {
            Self::Empty => return None,
            Self::Full => return Some(id.to_owned()),
            Self::SlabBottom => "type=bottom".to_owned(),
            Self::SlabTop => "type=top".to_owned(),
            Self::Stairs { facing, top } => format!(
                "facing={},half={},shape=straight",
                facing.name(),
                if top { "top" } else { "bottom" }
            ),
            Self::Wall => "east=none,north=none,south=none,up=true,west=none".to_owned(),
            Self::Pane { axis } => match axis {
                Axis::X => "east=true,north=false,south=false,west=true",
                Axis::Z => "east=false,north=true,south=true,west=false",
            }
            .to_owned(),
            Self::Carpet | Self::PressurePlate => return Some(id.to_owned()),
            Self::Trapdoor { half, facing, open } => format!(
                "half={},facing={},open={open}",
                if half == Half::Top { "top" } else { "bottom" },
                facing.name()
            ),
            Self::Snow { layers } if (1..=7).contains(&layers) => format!("layers={layers}"),
            Self::Snow { .. } => return None,
            Self::Fence => "east=false,north=false,south=false,west=false".to_owned(),
        };
        Some(format!("{id}[{props}]"))
    }
}

/// Occupancy of a shape with the supplied matching block id, in half-cells and 1/16? voxels.
pub fn coverage(shape: &CellShape, id: &str) -> (u8, u16) {
    coverage_in(&crate::catalog::active(), shape, id)
}

fn coverage_in(catalog: &crate::catalog::BlockCatalog, shape: &CellShape, id: &str) -> (u8, u16) {
    let (mask, volume, _, _) = geometry_in(catalog, shape, id);
    (mask, volume)
}

/// Occupancy and the enclosing voxel box of a candidate in sixteenths.
pub fn candidate_geometry(shape: &CellShape, id: &str) -> (u8, u16, [u8; 3], [u8; 3]) {
    geometry_in(&crate::catalog::active(), shape, id)
}

fn geometry_in(
    catalog: &crate::catalog::BlockCatalog,
    shape: &CellShape,
    id: &str,
) -> (u8, u16, [u8; 3], [u8; 3]) {
    let Some(state) = shape.state(id) else {
        return (0, 0, [0; 3], [0; 3]);
    };
    let Some(cache) = catalog.baked() else {
        let (mask, volume) = coverage_from_shape(&state);
        let boxes = match crate::shape::shape_of(&state) {
            crate::shape::Shape::Cube => return (mask, volume, [0; 3], [16; 3]),
            crate::shape::Shape::Cross => return (0, 0, [0; 3], [0; 3]),
            crate::shape::Shape::Boxes(boxes) => boxes,
        };
        let mut lo = [16; 3];
        let mut hi = [0; 3];
        for (a, b) in boxes {
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        return (mask, volume, lo, hi);
    };
    let model = cache.get(&state, 0);
    let boxes: Vec<_> = model
        .boxes
        .iter()
        .filter_map(|b| {
            let matrix = glam::Mat3::from_cols(
                Vec3::from_array(b[1]),
                Vec3::from_array(b[2]),
                Vec3::from_array(b[3]),
            );
            (matrix.determinant().abs() > 1e-8).then(|| (Vec3::from_array(b[0]), matrix.inverse()))
        })
        .collect();
    let mut mask = 0;
    let mut volume = 0;
    let mut lo = [16; 3];
    let mut hi = [0; 3];
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                let p = (Vec3::new(x as f32, y as f32, z as f32) + Vec3::splat(0.5)) / 16.0;
                if boxes.iter().any(|(origin, inverse)| {
                    let local = *inverse * (p - *origin);
                    local.cmpge(Vec3::ZERO).all() && local.cmplt(Vec3::ONE).all()
                }) {
                    volume += 1;
                    for (k, v) in [x, y, z].into_iter().enumerate() {
                        lo[k] = lo[k].min(v as u8);
                        hi[k] = hi[k].max(v as u8 + 1);
                    }
                    mask |=
                        1 << (u32::from(x >= 8) | u32::from(y >= 8) << 1 | u32::from(z >= 8) << 2);
                }
            }
        }
    }
    if volume == 0 {
        lo = [0; 3];
    }
    (mask, volume, lo, hi)
}

/// Pick the closest supplied partial candidate. Face order is down, up,
/// north, south, west, east. IDs must correspond to their candidate shapes.
pub fn choose_partial(
    cell: &CellColor,
    exposed: [bool; 6],
    candidates: &[(CellShape, &str)],
) -> Option<CellShape> {
    choose_partial_cached(cell, exposed, candidates, &mut Vec::new())
}

type Geometry = (u8, u16, [u8; 3], [u8; 3]);

/// [`choose_partial`] keeping each candidate's geometry in `memo` across
/// cells: measuring one is a pass over 16^3 voxels.
fn choose_partial_cached<'a>(
    cell: &CellColor,
    exposed: [bool; 6],
    candidates: &[(CellShape, &'a str)],
    memo: &mut Vec<(CellShape, &'a str, Geometry)>,
) -> Option<CellShape> {
    if cell.n == 0 || (0..3).any(|k| cell.lo[k] > cell.hi[k] || cell.hi[k] > 16) {
        return None;
    }
    let volume =
        |lo: [u8; 3], hi: [u8; 3]| -> i32 { (0..3).map(|k| i32::from(hi[k] - lo[k])).product() };
    let target_volume = volume(cell.lo, cell.hi);
    let score = |lo: [u8; 3], hi: [u8; 3], v: i32| -> i32 {
        let bounds: i32 = (0..3)
            .map(|k| {
                (i32::from(lo[k]) - i32::from(cell.lo[k])).abs()
                    + (i32::from(hi[k]) - i32::from(cell.hi[k])).abs()
            })
            .sum();
        bounds * 128 + (v - target_volume).abs()
    };
    let full_score = score([0; 3], [16; 3], 4096);
    let mut best = None;
    let mut best_score = full_score.saturating_sub(256);
    for &(mut shape, id) in candidates {
        if matches!(shape, CellShape::Full | CellShape::Empty) {
            continue;
        }
        if matches!(shape, CellShape::Snow { .. }) {
            shape = CellShape::Snow {
                layers: u16::from(cell.hi[1]).div_ceil(2).clamp(1, 7) as u8,
            };
        }
        let (mask, v, lo, hi) = match memo.iter().find(|m| m.0 == shape && m.1 == id) {
            Some(m) => m.2,
            None => {
                let g = candidate_geometry(&shape, id);
                memo.push((shape, id, g));
                g
            }
        };
        if v == 0 {
            continue;
        }
        let faces = [
            (1, false),
            (1, true),
            (2, false),
            (2, true),
            (0, false),
            (0, true),
        ];
        if faces.into_iter().enumerate().any(|(f, (axis, positive))| {
            exposed[f]
                && cell.faces & (1 << f) != 0
                && if positive {
                    cell.hi[axis] == 16 && hi[axis] < 16
                } else {
                    cell.lo[axis] == 0 && lo[axis] > 0
                }
        }) {
            continue;
        }
        let mut value =
            score(lo, hi, i32::from(v)) + ((cell.sub & !mask).count_ones() as i32) * 128;
        let n = cell.normal().abs();
        if matches!(
            shape,
            CellShape::Trapdoor { .. } | CellShape::Pane { .. } | CellShape::Wall
        ) && n.length_squared() > 0.0
        {
            let widths = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            let axis = (0..3).min_by_key(|&k| widths[k]).unwrap_or(0);
            value += ((1.0 - n[axis]) * 16.0) as i32;
        }
        if value < best_score {
            best_score = value;
            best = Some(shape);
        }
    }
    best
}

/// Resolve a partial block in the active catalog, subject to version and palette filters.
pub fn partial_block(
    full: &str,
    shape: &CellShape,
    data_version: i32,
    allowed: impl Fn(&str) -> bool,
) -> Option<String> {
    let name = crate::blockstate::base_id(full)
        .strip_prefix("minecraft:")
        .unwrap_or(crate::blockstate::base_id(full));
    let suffix = match shape {
        CellShape::Wall => "wall",
        CellShape::Pane { .. } => "pane",
        CellShape::Carpet => "carpet",
        CellShape::Trapdoor { .. } => "trapdoor",
        CellShape::Fence => "fence",
        CellShape::PressurePlate => "pressure_plate",
        CellShape::Snow { layers: 1..=7 } if name == "snow_block" => "",
        _ => return None,
    };
    let stem = if let Some(stem) = name.strip_suffix("_bricks") {
        format!("{stem}_brick")
    } else {
        name.strip_suffix("_planks")
            .or_else(|| name.strip_suffix("_wool"))
            .or_else(|| name.strip_suffix("_block"))
            .unwrap_or(name)
            .to_owned()
    };
    let id = if suffix.is_empty() {
        "minecraft:snow".to_owned()
    } else {
        format!("minecraft:{stem}_{suffix}")
    };
    let catalog = crate::catalog::active();
    let info = &catalog.get(&id)?.info;
    if !version::find(&info.added).is_ok_and(|v| v.data_version <= data_version) || !allowed(&id) {
        return None;
    }
    shape.state(&id)
}

/// What stands around a cell: the surface cells, to tell which side of a
/// sample is the outside.
pub struct Neighbors<'a> {
    surface: &'a SurfaceMap,
    at: UVec3,
}

impl<'a> Neighbors<'a> {
    pub fn new(surface: &'a SurfaceMap, at: UVec3) -> Self {
        Neighbors { surface, at }
    }

    pub fn occupied(&self, d: IVec3) -> bool {
        let p = self.at.as_ivec3() + d;
        p.cmpge(IVec3::ZERO).all() && self.surface.contains_key(&p.as_uvec3())
    }
}

/// The unit step along the axis `n` points most along.
fn step(n: Vec3) -> IVec3 {
    let a = n.abs();
    if a.x >= a.y && a.x >= a.z {
        IVec3::new(n.x.signum() as i32, 0, 0)
    } else if a.y >= a.z {
        IVec3::new(0, n.y.signum() as i32, 0)
    } else {
        IVec3::new(0, 0, n.z.signum() as i32)
    }
}

/// Which block shape fits the cell. A cell the surface leaves in a single
/// half (lower or upper) becomes a slab there; a cell crossed by a sloped
/// surface becomes a stair climbing the slope; anything else stays full.
pub fn choose_shape(cell: &CellColor, nb: &Neighbors) -> CellShape {
    let sub = cell.sub;
    if sub == 0 {
        return CellShape::Full;
    }
    if sub & UPPER == 0 {
        return CellShape::SlabBottom;
    }
    if sub & LOWER == 0 {
        return CellShape::SlabTop;
    }
    let mut n = cell.normal();
    if n == Vec3::ZERO || cell.coherence() < MIN_COHERENCE {
        return CellShape::Full;
    }
    // Windings differ between models: the outside is the side with air.
    let s = step(n);
    if nb.occupied(s) && !nb.occupied(-s) {
        n = -n;
    }
    let horizontal = Vec3::new(n.x, 0.0, n.z);
    if !TILT.contains(&n.y.abs()) || horizontal.length() < MIN_HORIZONTAL {
        return CellShape::Full;
    }
    // Uphill is against the horizontal part of the normal.
    let facing = if n.x.abs() >= n.z.abs() {
        if n.x > 0.0 {
            Facing::West
        } else {
            Facing::East
        }
    } else if n.z > 0.0 {
        Facing::North
    } else {
        Facing::South
    };
    CellShape::Stairs {
        facing,
        top: n.y < 0.0,
    }
}

/// The block id for `base` as a `suffix` (`"stairs"`, `"slab"`) variant, if
/// the game has it by `data_version`: `oak_planks` -> `oak_stairs`,
/// `stone_bricks` -> `stone_brick_stairs`.
fn variant(base: &str, suffix: &str, data_version: i32) -> Option<String> {
    let name = base.strip_prefix("minecraft:").unwrap_or(base);
    let stems = [
        name.to_string(),
        name.strip_suffix("_planks").unwrap_or(name).to_string(),
        name.strip_suffix("_block").unwrap_or(name).to_string(),
        name.strip_suffix('s').unwrap_or(name).to_string(),
    ];
    let reg = BlockRegistry::bundled();
    stems.iter().find_map(|stem| {
        let id = format!("minecraft:{stem}_{suffix}");
        let info = reg.get(&id)?;
        version::find(&info.added)
            .is_ok_and(|v| v.data_version <= data_version)
            .then_some(id)
    })
}

fn intern(grid: &mut BlockGrid, id: &str) -> u16 {
    match grid.palette.iter().position(|p| p == id) {
        Some(i) => i as u16,
        None => {
            grid.palette.push(id.to_string());
            (grid.palette.len() - 1) as u16
        }
    }
}

/// Sorted surface cells: the order work is done in, whatever the map's.
fn sorted(surface: &SurfaceMap) -> Vec<UVec3> {
    let mut cells: Vec<UVec3> = surface.keys().copied().collect();
    cells.sort_unstable_by_key(|c| (c.y, c.z, c.x));
    cells
}

/// Turns surface cells into slabs and stairs of their material where the
/// shape says so and the game has that block. Never adds a block.
pub fn apply_slopes(grid: &mut BlockGrid, surface: &SurfaceMap, data_version: i32) {
    apply_slopes_filtered(grid, surface, data_version, &|_| true);
}

pub fn apply_slopes_filtered(
    grid: &mut BlockGrid,
    surface: &SurfaceMap,
    data_version: i32,
    allowed: &dyn Fn(&str) -> bool,
) {
    let candidates = [
        (CellShape::SlabBottom, "minecraft:stone_slab"),
        (CellShape::SlabTop, "minecraft:stone_slab"),
        (CellShape::Carpet, "minecraft:white_carpet"),
        (CellShape::Fence, "minecraft:oak_fence"),
        (CellShape::Wall, "minecraft:stone_brick_wall"),
        (CellShape::Pane { axis: Axis::X }, "minecraft:glass_pane"),
        (CellShape::Pane { axis: Axis::Z }, "minecraft:glass_pane"),
        (CellShape::PressurePlate, "minecraft:oak_pressure_plate"),
        (CellShape::Snow { layers: 1 }, "minecraft:snow"),
        (
            CellShape::Trapdoor {
                half: Half::Bottom,
                facing: Facing::North,
                open: false,
            },
            "minecraft:oak_trapdoor",
        ),
        (
            CellShape::Trapdoor {
                half: Half::Top,
                facing: Facing::North,
                open: false,
            },
            "minecraft:oak_trapdoor",
        ),
        (
            CellShape::Trapdoor {
                half: Half::Bottom,
                facing: Facing::North,
                open: true,
            },
            "minecraft:oak_trapdoor",
        ),
        (
            CellShape::Trapdoor {
                half: Half::Bottom,
                facing: Facing::South,
                open: true,
            },
            "minecraft:oak_trapdoor",
        ),
        (
            CellShape::Trapdoor {
                half: Half::Bottom,
                facing: Facing::East,
                open: true,
            },
            "minecraft:oak_trapdoor",
        ),
        (
            CellShape::Trapdoor {
                half: Half::Bottom,
                facing: Facing::West,
                open: true,
            },
            "minecraft:oak_trapdoor",
        ),
    ];
    let cells = sorted(surface);
    let mut shapes: HashMap<UVec3, CellShape> = cells
        .iter()
        .map(|&c| (c, choose_shape(&surface[&c], &Neighbors::new(surface, c))))
        .collect();
    // A top slab under a bottom slab is a whole block of a surface that
    // is nothing like that thick: keep one full block, drop the other.
    for &c in &cells {
        let up = c + UVec3::Y;
        if shapes.get(&c) == Some(&CellShape::SlabTop)
            && shapes.get(&up) == Some(&CellShape::SlabBottom)
        {
            shapes.insert(c, CellShape::Full);
            shapes.insert(up, CellShape::Empty);
        }
    }
    let mut memo = Vec::new();
    for &c in &cells {
        let at = grid.index(c);
        let current = grid.palette[grid.cells[at] as usize].clone();
        let original = shapes[&c];
        let merged_slab = original == CellShape::Full
            && shapes.get(&(c + UVec3::Y)) == Some(&CellShape::Empty)
            && choose_shape(&surface[&c], &Neighbors::new(surface, c)) == CellShape::SlabTop;
        if !merged_slab
            && surface[&c].lo != surface[&c].hi
            && !matches!(original, CellShape::Stairs { .. } | CellShape::Empty)
        {
            if let Some(shape) =
                choose_partial_cached(&surface[&c], exposed(c, surface), &candidates, &mut memo)
            {
                if !matches!(shape, CellShape::SlabBottom | CellShape::SlabTop) {
                    if let Some(id) = partial_block(&current, &shape, data_version, allowed) {
                        grid.cells[at] = intern(grid, &id);
                    }
                    continue;
                }
            }
        }
        let id = match original {
            CellShape::Full => continue,
            CellShape::Empty => {
                grid.cells[at] = 0;
                continue;
            }
            CellShape::SlabBottom => {
                variant(&current, "slab", data_version).map(|b| format!("{b}[type=bottom]"))
            }
            CellShape::SlabTop => {
                variant(&current, "slab", data_version).map(|b| format!("{b}[type=top]"))
            }
            CellShape::Wall
            | CellShape::Pane { .. }
            | CellShape::Carpet
            | CellShape::Trapdoor { .. }
            | CellShape::Snow { .. }
            | CellShape::Fence
            | CellShape::PressurePlate => continue,
            CellShape::Stairs { facing, top } => {
                variant(&current, "stairs", data_version).map(|b| {
                    format!(
                        "{b}[facing={},half={},shape=straight]",
                        facing.name(),
                        if top { "top" } else { "bottom" }
                    )
                })
            }
        };
        if let Some(id) = id {
            grid.cells[at] = intern(grid, &id);
        }
    }
}

/// `(color name, sRGB)` of the stained glass panes' dyes; white is plain glass.
const GLASS: [(&str, [u8; 3]); 16] = [
    ("white", [249, 255, 254]),
    ("orange", [249, 128, 29]),
    ("magenta", [199, 78, 189]),
    ("light_blue", [58, 179, 218]),
    ("yellow", [254, 216, 61]),
    ("lime", [128, 199, 31]),
    ("pink", [243, 139, 170]),
    ("gray", [71, 79, 82]),
    ("light_gray", [157, 157, 151]),
    ("cyan", [22, 156, 156]),
    ("purple", [137, 50, 184]),
    ("blue", [60, 68, 170]),
    ("brown", [131, 84, 50]),
    ("green", [94, 124, 22]),
    ("red", [176, 46, 38]),
    ("black", [29, 29, 33]),
];

/// The glass block closest in color to `linear` (a mean linear RGB).
pub fn glass_for(linear: Vec3) -> &'static str {
    let lab = linear_to_oklab(linear);
    let nearest = GLASS
        .iter()
        .enumerate()
        .map(|(i, (_, rgb))| {
            let c = Vec3::new(
                srgb8_to_linear(rgb[0]),
                srgb8_to_linear(rgb[1]),
                srgb8_to_linear(rgb[2]),
            );
            (i, (linear_to_oklab(c) - lab).length_squared())
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    match nearest {
        0 => "minecraft:glass",
        1 => "minecraft:orange_stained_glass",
        2 => "minecraft:magenta_stained_glass",
        3 => "minecraft:light_blue_stained_glass",
        4 => "minecraft:yellow_stained_glass",
        5 => "minecraft:lime_stained_glass",
        6 => "minecraft:pink_stained_glass",
        7 => "minecraft:gray_stained_glass",
        8 => "minecraft:light_gray_stained_glass",
        9 => "minecraft:cyan_stained_glass",
        10 => "minecraft:purple_stained_glass",
        11 => "minecraft:blue_stained_glass",
        12 => "minecraft:brown_stained_glass",
        13 => "minecraft:green_stained_glass",
        14 => "minecraft:red_stained_glass",
        _ => "minecraft:black_stained_glass",
    }
}

/// Puts glass in the cells only translucent samples reached; an opaque
/// cell keeps its block. Returns how many cells became glass.
pub fn glass_candidates<'a>(
    table: &'a crate::blocks::BlockTable,
    baked: &crate::model::BakedCache,
) -> Vec<&'a crate::blocks::BlockColor> {
    glass_candidates_with(table, |id| baked.get(id, 0).translucent_hint)
}

fn glass_candidates_with(
    table: &crate::blocks::BlockTable,
    translucent_hint: impl Fn(&str) -> bool,
) -> Vec<&crate::blocks::BlockColor> {
    table
        .blocks
        .iter()
        .filter(|b| b.opacity.is_some_and(|a| a < 0.95) && translucent_hint(&b.id))
        .collect()
}

fn glass_for_sample(
    linear: Vec3,
    alpha: f32,
    table: Option<&crate::blocks::BlockTable>,
    measured: bool,
) -> String {
    if measured {
        if let Some(candidates) = table
            .map(|table| {
                if let Some(baked) = crate::catalog::active().baked() {
                    glass_candidates(table, baked)
                } else {
                    // Synthetic tables are used by unit tests; production catalogs with
                    // client measurements always carry a baked cache.
                    table
                        .blocks
                        .iter()
                        .filter(|b| b.opacity.is_some_and(|a| a < 0.95))
                        .collect()
                }
            })
            .filter(|v: &Vec<&crate::blocks::BlockColor>| !v.is_empty())
        {
            let lab = linear_to_oklab(linear);
            if let Some(best) = candidates.into_iter().min_by(|a, b| {
                let score = |block: &crate::blocks::BlockColor| {
                    let c = Vec3::new(
                        srgb8_to_linear(block.rgb[0]),
                        srgb8_to_linear(block.rgb[1]),
                        srgb8_to_linear(block.rgb[2]),
                    );
                    (linear_to_oklab(c) - lab).length_squared()
                        + 0.5 * (alpha - block.opacity.unwrap_or(1.0)).abs()
                };
                score(a).total_cmp(&score(b))
            }) {
                return best.id.clone();
            }
        }
    }
    glass_for(linear).to_owned()
}

pub fn apply_glass(
    grid: &mut BlockGrid,
    glass: &SurfaceMap,
    surface: &SurfaceMap,
    table: Option<&crate::blocks::BlockTable>,
    measured: bool,
) -> usize {
    let mut n = 0;
    for c in sorted(glass) {
        if surface.contains_key(&c) {
            continue;
        }
        let at = grid.index(c);
        if grid.cells[at] != 0 {
            continue;
        }
        let color = &glass[&c];
        let alpha = color.alpha_sum / color.n.max(1) as f32;
        let id = glass_for_sample(color.mean(), alpha, table, measured);
        grid.cells[at] = intern(grid, &id);
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Material, Mesh};
    use crate::report::NoReport;
    use crate::sample::{sample_surface, sample_with_glass};

    const LATEST: i32 = 4671;

    fn box_cell(lo: [u8; 3], hi: [u8; 3]) -> CellColor {
        CellColor {
            n: 1,
            lo,
            hi,
            ..CellColor::default()
        }
    }

    #[test]
    fn thin_bottom_layer_becomes_carpet() {
        let cell = box_cell([0, 0, 0], [16, 1, 16]);
        assert_eq!(
            choose_partial(
                &cell,
                [true; 6],
                &[
                    (CellShape::Carpet, "minecraft:white_carpet"),
                    (CellShape::PressurePlate, "minecraft:oak_pressure_plate")
                ]
            ),
            Some(CellShape::Carpet)
        );
    }
    #[test]
    fn thin_post_becomes_fence() {
        let cell = box_cell([6, 0, 6], [10, 16, 10]);
        assert_eq!(
            choose_partial(
                &cell,
                [true; 6],
                &[
                    (CellShape::Wall, "minecraft:stone_wall"),
                    (CellShape::Fence, "minecraft:oak_fence")
                ]
            ),
            Some(CellShape::Fence)
        );
    }
    #[test]
    fn snow_layers_by_height() {
        let cell = box_cell([0, 0, 0], [16, 6, 16]);
        assert_eq!(
            choose_partial(
                &cell,
                [true; 6],
                &[(CellShape::Snow { layers: 1 }, "minecraft:snow")]
            ),
            Some(CellShape::Snow { layers: 3 })
        );
    }
    #[test]
    fn trapdoor_on_vertical_thin_face() {
        let cell = box_cell([0, 0, 13], [16, 16, 16]);
        let shape = CellShape::Trapdoor {
            half: Half::Bottom,
            facing: Facing::North,
            open: true,
        };
        assert_eq!(
            choose_partial(&cell, [true; 6], &[(shape, "minecraft:oak_trapdoor")]),
            Some(shape)
        );
    }
    #[test]
    fn pane_for_thin_glass_wall() {
        let cell = box_cell([0, 0, 7], [16, 16, 9]);
        let shape = CellShape::Pane { axis: Axis::X };
        assert_eq!(
            choose_partial(&cell, [true; 6], &[(shape, "minecraft:glass_pane")]),
            Some(shape)
        );
    }
    #[test]
    fn wall_for_stone_post() {
        let cell = box_cell([4, 0, 4], [12, 16, 12]);
        assert_eq!(
            choose_partial(
                &cell,
                [true; 6],
                &[
                    (CellShape::Fence, "minecraft:oak_fence"),
                    (CellShape::Wall, "minecraft:stone_wall")
                ]
            ),
            Some(CellShape::Wall)
        );
    }
    #[test]
    fn full_cube_returns_none() {
        let cell = box_cell([0; 3], [16; 3]);
        assert_eq!(
            choose_partial(
                &cell,
                [true; 6],
                &[
                    (CellShape::Wall, "minecraft:stone_wall"),
                    (CellShape::Carpet, "minecraft:white_carpet")
                ]
            ),
            None
        );
    }
    #[test]
    fn exposed_sampled_face_must_not_be_empty() {
        let mut cell = box_cell([0, 0, 0], [16, 1, 16]);
        cell.faces = 1 << 4;
        assert_eq!(
            choose_partial(
                &cell,
                [true; 6],
                &[(CellShape::PressurePlate, "minecraft:oak_pressure_plate")]
            ),
            None
        );
    }

    #[test]
    fn no_jar_coverage_from_shape_rs() {
        assert_eq!(coverage_from_shape("minecraft:white_carpet"), (0x33, 256));
        assert_eq!(
            coverage_from_shape("minecraft:snow[layers=3]"),
            (0x33, 1536)
        );
        assert_eq!(coverage_from_shape("minecraft:oak_fence"), (0xff, 256));
    }

    #[test]
    fn partial_block_families() {
        let trapdoor = CellShape::Trapdoor {
            half: Half::Bottom,
            facing: Facing::North,
            open: false,
        };
        for (full, shape, expected) in [
            (
                "stone_bricks",
                CellShape::Wall,
                "minecraft:stone_brick_wall[east=none,north=none,south=none,up=true,west=none]",
            ),
            ("white_wool", CellShape::Carpet, "minecraft:white_carpet"),
            (
                "oak_planks",
                CellShape::Fence,
                "minecraft:oak_fence[east=false,north=false,south=false,west=false]",
            ),
            (
                "oak_planks",
                trapdoor,
                "minecraft:oak_trapdoor[half=bottom,facing=north,open=false]",
            ),
            (
                "oak_planks",
                CellShape::PressurePlate,
                "minecraft:oak_pressure_plate",
            ),
            (
                "snow_block",
                CellShape::Snow { layers: 3 },
                "minecraft:snow[layers=3]",
            ),
            (
                "white_stained_glass",
                CellShape::Pane { axis: Axis::X },
                "minecraft:white_stained_glass_pane[east=true,north=false,south=false,west=true]",
            ),
        ] {
            assert_eq!(
                partial_block(full, &shape, LATEST, |_| true).as_deref(),
                Some(expected)
            );
        }
        assert_eq!(
            partial_block("snow_block", &CellShape::Snow { layers: 8 }, LATEST, |_| {
                true
            }),
            None
        );
    }

    #[test]
    fn missing_partial_falls_back_to_full() {
        let full = "minecraft:red_wool";
        assert_eq!(
            partial_block(full, &CellShape::Fence, LATEST, |_| true)
                .unwrap_or_else(|| full.to_owned()),
            full
        );
        assert_eq!(
            partial_block("white_wool", &CellShape::Carpet, LATEST, |_| false),
            None
        );
    }

    #[test]
    fn version_filter_respected() {
        assert_eq!(
            partial_block("cut_copper", &CellShape::Wall, 2586, |_| true),
            None
        );
        assert!(partial_block("stone_bricks", &CellShape::Wall, LATEST, |_| true).is_some());
    }

    #[test]
    fn coverage_uses_baked_jar_cuboids() {
        let dir = tempfile::tempdir().unwrap();
        let mut jar = crate::assets::test_jar::Zip::new();
        jar.version("1.21.4", 4189);
        jar.blockstate(
            "white_carpet",
            r#"{"variants":{"":{"model":"block/custom"}}}"#,
        );
        jar.file("assets/minecraft/models/block/custom.json", br#"{"elements":[{"from":[0,0,0],"to":[16,4,16],"faces":{}},{"from":[0,0,0],"to":[16,2,16],"faces":{}}]}"#);
        let path = jar.finish(dir.path(), "client.jar");
        let catalog = crate::catalog::BlockCatalog::from_client(&[path], &[], &NoReport).unwrap();
        assert_eq!(
            coverage_in(&catalog, &CellShape::Carpet, "minecraft:white_carpet"),
            (0x33, 1024)
        );
    }

    #[test]
    fn coverage_for_all_shapes_without_jar() {
        for (shape, id, expected) in [
            (CellShape::Full, "minecraft:stone", (255, 4096)),
            (CellShape::Empty, "minecraft:air", (0, 0)),
            (CellShape::SlabBottom, "minecraft:stone_slab", (0x33, 2048)),
            (CellShape::SlabTop, "minecraft:stone_slab", (0xcc, 2048)),
            (CellShape::Carpet, "minecraft:white_carpet", (0x33, 256)),
            (
                CellShape::Snow { layers: 3 },
                "minecraft:snow",
                (0x33, 1536),
            ),
            (CellShape::Fence, "minecraft:oak_fence", (255, 256)),
            (CellShape::Wall, "minecraft:stone_brick_wall", (255, 1024)),
            (
                CellShape::PressurePlate,
                "minecraft:oak_pressure_plate",
                (0x33, 196),
            ),
            (
                CellShape::Trapdoor {
                    half: Half::Top,
                    facing: Facing::North,
                    open: false,
                },
                "minecraft:oak_trapdoor",
                (0xcc, 768),
            ),
        ] {
            assert_eq!(
                coverage_in(&crate::catalog::BlockCatalog::bundled(), &shape, id),
                expected,
                "{shape:?}"
            );
        }
    }

    fn cell(sub: u8, n: [f32; 3]) -> CellColor {
        let s = |v: f32| (v * (1 << 20) as f32) as i64 * 4;
        CellColor {
            sum: Vec3::ONE * 4.0,
            n: 4,
            nsum: [s(n[0]), s(n[1]), s(n[2])],
            sub,
            ..Default::default()
        }
    }

    fn shape(c: &CellColor) -> CellShape {
        choose_shape(c, &Neighbors::new(&SurfaceMap::new(), UVec3::splat(5)))
    }

    #[test]
    fn fill_below_threshold_becomes_bottom_slab() {
        let low = cell(0x03, [0.0, 1.0, 0.0]);
        assert!(low.fill() <= 0.25);
        assert_eq!(shape(&low), CellShape::SlabBottom);
        assert_eq!(shape(&cell(0xC0, [0.0, 1.0, 0.0])), CellShape::SlabTop);
        assert_eq!(shape(&cell(0xFF, [0.0, 1.0, 0.0])), CellShape::Full);
        assert_eq!(shape(&cell(0, [0.0, 1.0, 0.0])), CellShape::Full);
    }

    #[test]
    fn diagonal_surface_becomes_stairs_facing_uphill() {
        // A top surface rising towards +x leans its normal to -x.
        let up_east = cell(0x99, [-0.7, 0.7, 0.0]);
        assert_eq!(
            shape(&up_east),
            CellShape::Stairs {
                facing: Facing::East,
                top: false
            }
        );
        let up_north = cell(0x99, [0.0, 0.7, 0.7]);
        assert_eq!(
            shape(&up_north),
            CellShape::Stairs {
                facing: Facing::North,
                top: false
            }
        );
        // A ceiling sloping the same way: upside-down stairs.
        let ceiling = cell(0x66, [0.7, -0.7, 0.0]);
        assert_eq!(
            shape(&ceiling),
            CellShape::Stairs {
                facing: Facing::West,
                top: true
            }
        );
        // Too steep or too flat stays a full block.
        assert_eq!(shape(&cell(0x99, [-0.99, 0.1, 0.0])), CellShape::Full);
        // An edge between two faces is not a slope: the normals disagree.
        let mut edge = cell(0x99, [-0.7, 0.7, 0.0]);
        edge.nsum = [-(1 << 20) * 2, (1 << 20) * 2, 0];
        assert!(edge.coherence() < 0.8);
        assert_eq!(shape(&edge), CellShape::Full);
        assert_eq!(shape(&cell(0x99, [-0.1, 0.99, 0.0])), CellShape::Full);
    }

    #[test]
    fn normal_is_flipped_towards_the_air_side() {
        // The winding says the surface faces up-and-west, but the cell on
        // that side is solid: the outside is east.
        let c = cell(0x99, [-0.7, 0.7, 0.0]);
        let mut surface = SurfaceMap::new();
        surface.insert(UVec3::new(4, 5, 5), c);
        let nb = Neighbors::new(&surface, UVec3::new(5, 5, 5));
        assert_eq!(
            choose_shape(&c, &nb),
            CellShape::Stairs {
                facing: Facing::West,
                top: true
            }
        );
    }

    #[test]
    fn stairs_are_only_used_when_the_game_has_them() {
        assert_eq!(
            variant("minecraft:oak_planks", "stairs", LATEST).as_deref(),
            Some("minecraft:oak_stairs")
        );
        assert_eq!(
            variant("minecraft:stone_bricks", "slab", LATEST).as_deref(),
            Some("minecraft:stone_brick_slab")
        );
        assert_eq!(variant("minecraft:red_wool", "slab", LATEST), None);
        // Cut copper stairs did not exist in 1.16 (data version 2586).
        assert_eq!(variant("minecraft:cut_copper", "stairs", 2586), None);
        assert!(variant("minecraft:cut_copper", "stairs", LATEST).is_some());
    }

    fn grid_of(block: &str, cells: &[UVec3], size: UVec3) -> BlockGrid {
        let mut g = BlockGrid {
            size,
            palette: vec!["minecraft:air".into(), block.into()],
            cells: vec![0; (size.x * size.y * size.z) as usize],
        };
        for &c in cells {
            let i = g.index(c);
            g.cells[i] = 1;
        }
        g
    }

    #[test]
    fn apply_slopes_swaps_in_place_and_never_adds_blocks() {
        let size = UVec3::new(8, 8, 8);
        let mut surface = SurfaceMap::new();
        let stairs = UVec3::new(2, 2, 2);
        let slab = UVec3::new(4, 2, 2);
        let wool = UVec3::new(6, 2, 2);
        surface.insert(stairs, cell(0x99, [-0.7, 0.7, 0.0]));
        surface.insert(slab, cell(0x33, [0.0, 1.0, 0.0]));
        surface.insert(wool, cell(0x33, [0.0, 1.0, 0.0]));
        let mut g = grid_of("minecraft:oak_planks", &[stairs, slab], size);
        let i = g.index(wool);
        g.palette.push("minecraft:red_wool".into());
        g.cells[i] = 2;
        let before = g.total_blocks();
        apply_slopes(&mut g, &surface, LATEST);
        assert_eq!(g.total_blocks(), before);
        let name = |g: &BlockGrid, c| g.palette[g.cells[g.index(c)] as usize].clone();
        assert_eq!(
            name(&g, stairs),
            "minecraft:oak_stairs[facing=east,half=bottom,shape=straight]"
        );
        assert_eq!(name(&g, slab), "minecraft:oak_slab[type=bottom]");
        assert_eq!(
            name(&g, wool),
            "minecraft:red_wool",
            "no slab of wool exists"
        );
    }

    #[test]
    fn one_voxel_thick_wall_never_doubles_blocks() {
        // A thin sheet on a cell boundary: samples fall just below and just
        // above it, so the cell under holds an upper layer and the cell over
        // a lower one. Two slabs would make it a block thick.
        let size = UVec3::new(4, 4, 4);
        let mut surface = SurfaceMap::new();
        for x in 0..4 {
            for z in 0..4 {
                surface.insert(UVec3::new(x, 1, z), cell(0xC0, [0.0, 1.0, 0.0]));
                surface.insert(UVec3::new(x, 2, z), cell(0x03, [0.0, 1.0, 0.0]));
            }
        }
        let cells: Vec<UVec3> = surface.keys().copied().collect();
        let mut g = grid_of("minecraft:stone", &cells, size);
        let before = g.total_blocks();
        apply_slopes(&mut g, &surface, LATEST);
        assert_eq!(g.total_blocks(), before / 2, "one block thick, not two");
        for x in 0..4 {
            for z in 0..4 {
                let lower = &g.palette[g.cells[g.index(UVec3::new(x, 1, z))] as usize];
                assert_eq!(lower, "minecraft:stone");
                assert_eq!(g.cells[g.index(UVec3::new(x, 2, z))], 0);
            }
        }
    }

    /// A 2x2 quad at `z = 1` facing +z, with the given alpha.
    fn quad(alpha: f32, color: [f32; 3]) -> Mesh {
        let mut m = crate::mesh::unit_cube_mesh(true);
        m.materials[0] = Material {
            base_color: [color[0], color[1], color[2], alpha],
            texture: None,
        };
        m
    }

    #[test]
    fn alpha_hole_stays_empty() {
        let dims = UVec3::splat(8);
        let mesh = quad(0.02, [1.0, 0.0, 0.0]);
        let s = sample_with_glass(&mesh, dims, &NoReport).unwrap();
        assert!(s.surface.is_empty() && s.glass.is_empty());
    }

    #[test]
    fn translucent_texture_becomes_stained_glass_when_enabled() {
        let red = [
            srgb8_to_linear(176),
            srgb8_to_linear(46),
            srgb8_to_linear(38),
        ];
        let mut mesh = quad(0.3, red);
        let dims = crate::transform::normalize(
            &mut mesh,
            crate::transform::Up::Y,
            crate::transform::SizeSpec::Size(8),
        )
        .unwrap();
        let s = sample_with_glass(&mesh, dims, &NoReport).unwrap();
        assert!(s.surface.is_empty(), "opaque sampling never sees it");
        assert!(!s.glass.is_empty());
        let mut g = BlockGrid {
            size: dims,
            palette: vec!["minecraft:air".into()],
            cells: vec![0; (dims.x * dims.y * dims.z) as usize],
        };
        let n = apply_glass(&mut g, &s.glass, &s.surface, None, false);
        assert_eq!(n, s.glass.len());
        assert!(
            g.palette.iter().any(|p| p == "minecraft:red_stained_glass"),
            "{:?}",
            g.palette
        );
        // Without the glass pass the grid stays empty, as today.
        assert_eq!(sample_surface(&mesh, dims).len(), 0);
    }

    #[test]
    fn glass_colors_pick_the_nearest_dye() {
        let lin = |r, g, b| Vec3::new(srgb8_to_linear(r), srgb8_to_linear(g), srgb8_to_linear(b));
        assert_eq!(glass_for(lin(255, 255, 255)), "minecraft:glass");
        assert_eq!(glass_for(lin(30, 60, 200)), "minecraft:blue_stained_glass");
        assert_eq!(glass_for(lin(10, 10, 10)), "minecraft:black_stained_glass");
        assert_eq!(
            glass_for(lin(250, 220, 60)),
            "minecraft:yellow_stained_glass"
        );
    }

    fn glass_test_table() -> crate::blocks::BlockTable {
        use crate::blocks::BlockColor;
        crate::blocks::BlockTable {
            format: 1,
            generated_from: vec![],
            blocks: vec![
                BlockColor {
                    id: "minecraft:ice".into(),
                    rgb: [150, 190, 230],
                    faces: None,
                    opacity: Some(0.3),
                    added: "1.20".into(),
                },
                BlockColor {
                    id: "minecraft:slime_block".into(),
                    rgb: [150, 190, 230],
                    faces: None,
                    opacity: Some(0.3),
                    added: "1.20".into(),
                },
                BlockColor {
                    id: "minecraft:honey_block".into(),
                    rgb: [150, 190, 230],
                    faces: None,
                    opacity: Some(0.9),
                    added: "1.20".into(),
                },
                BlockColor {
                    id: "minecraft:oak_leaves".into(),
                    rgb: [50, 130, 40],
                    faces: None,
                    opacity: Some(0.5),
                    added: "1.20".into(),
                },
            ],
        }
    }

    #[test]
    fn ice_and_slime_are_glass_candidates() {
        let t = glass_test_table();
        let ids: Vec<_> = glass_candidates_with(&t, |id| {
            id == "minecraft:ice" || id == "minecraft:slime_block"
        })
        .iter()
        .map(|b| b.id.as_str())
        .collect();
        assert!(ids.contains(&"minecraft:ice") && ids.contains(&"minecraft:slime_block"));
    }

    #[test]
    fn leaves_not_glass_candidate() {
        let t = glass_test_table();
        let cutout = crate::model::BakedModel {
            quads: Vec::new(),
            boxes: Vec::new(),
            occludes: [false; 6],
            full_cube: false,
            translucent_hint: false,
        };
        let ids = glass_candidates_with(&t, |id| {
            if id.ends_with("_leaves") {
                cutout.translucent_hint
            } else {
                true
            }
        })
        .iter()
        .map(|block| block.id.as_str())
        .collect::<Vec<_>>();
        assert!(!ids.iter().any(|id| id.ends_with("_leaves")));
    }

    #[test]
    fn opacity_drives_choice() {
        let t = glass_test_table();
        let c = Vec3::new(
            srgb8_to_linear(150),
            srgb8_to_linear(190),
            srgb8_to_linear(230),
        );
        assert_eq!(glass_for_sample(c, 0.3, Some(&t), true), "minecraft:ice");
        assert_eq!(
            glass_for_sample(c, 0.9, Some(&t), true),
            "minecraft:honey_block"
        );
    }

    #[test]
    fn no_jar_glass_list_unchanged() {
        let colors = [
            ([255, 255, 255], "minecraft:glass"),
            ([30, 60, 200], "minecraft:blue_stained_glass"),
            ([10, 10, 10], "minecraft:black_stained_glass"),
            ([250, 220, 60], "minecraft:yellow_stained_glass"),
        ];
        for (rgb, id) in colors {
            let c = Vec3::new(
                srgb8_to_linear(rgb[0]),
                srgb8_to_linear(rgb[1]),
                srgb8_to_linear(rgb[2]),
            );
            assert_eq!(glass_for_sample(c, 0.3, None, false), id);
        }
    }

    #[test]
    #[ignore = "requires a real Minecraft client jar in CANTERA_TEST_JAR"]
    fn converter_uses_client_colors() {
        let jar = std::env::var_os("CANTERA_TEST_JAR").expect("CANTERA_TEST_JAR");
        assert!(std::path::Path::new(&jar).exists());
        let catalog =
            crate::catalog::BlockCatalog::from_client(&[jar.into()], &[], &NoReport).unwrap();
        let measured = crate::colorgen::table_from_catalog(&catalog);
        let bundled = crate::blocks::BlockTable::bundled().unwrap();
        assert!(measured.blocks.iter().any(|b| bundled.get(&b.id).is_none()));
    }

    #[test]
    fn opaque_cells_keep_their_block_under_glass() {
        let mut surface = SurfaceMap::new();
        let c = UVec3::new(1, 1, 1);
        surface.insert(c, cell(0xFF, [0.0, 1.0, 0.0]));
        let mut g = grid_of("minecraft:stone", &[c], UVec3::splat(3));
        let mut glass = SurfaceMap::new();
        glass.insert(c, cell(0xFF, [0.0, 1.0, 0.0]));
        assert_eq!(apply_glass(&mut g, &glass, &surface, None, false), 0);
        assert_eq!(g.palette[g.cells[g.index(c)] as usize], "minecraft:stone");
    }

    #[test]
    fn shape_data_does_not_depend_on_the_thread_count() {
        let mut mesh = crate::mesh::unit_cube_mesh(false);
        let dims = crate::transform::normalize(
            &mut mesh,
            crate::transform::Up::Y,
            crate::transform::SizeSpec::Size(24),
        )
        .unwrap();
        let run = |threads: usize| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap()
                .install(|| sample_surface(&mesh, dims))
        };
        let (a, b) = (run(1), run(7));
        assert_eq!(a.len(), b.len());
        for (cell, c) in &a {
            assert_eq!(
                (c.nsum, c.sub, c.n),
                (b[cell].nsum, b[cell].sub, b[cell].n),
                "{cell}"
            );
        }
    }
}

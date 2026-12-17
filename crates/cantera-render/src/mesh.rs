//! Greedy meshing of 16³ sections: only faces that can be seen, merged into
//! the biggest rectangles of one block, at full resolution or coarser
//! (`lod` 1, 2, 3 = cells of 2³, 4³, 8³ blocks) for far views.

use crate::look::{look, Look};
use cantera_core::model::{fluid_of, mesh_fluid, Fluid, RenderLayer};
use cantera_core::shape::{shape_of, Box16, Shape};
use cantera_world::{BlockId, SectionKind, World};
use glam::IVec3;
use rustc_hash::FxHashMap;

#[cfg(test)]
static OCCLUSION_LOOKUPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Classic voxel per-vertex ambient occlusion level (`0..=3`, where `0` is
/// darkest and `3` is unoccluded).
pub fn vertex_ao(side1: bool, side2: bool, corner: bool) -> u8 {
    if side1 && side2 {
        0
    } else {
        3 - (side1 as u8 + side2 as u8 + corner as u8)
    }
}

/// Luminance multiplier for each AO level (`0..=3`).
pub const AO_CURVE: [f32; 4] = [0.48, 0.68, 0.84, 1.0];

/// A flat rectangle of one block face. `size` is 0 along the face's normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub min: [f32; 3],
    pub size: [f32; 3],
    /// 0:+x 1:-x 2:+y 3:-y 4:+z 5:-z
    pub face: u8,
    pub rgba: [u8; 4],
    pub layer: RenderLayer,
    pub ao: [u8; 4],
    pub emission: u8,
}

impl Quad {
    pub fn axis(&self) -> usize {
        usize::from(self.face / 2)
    }

    pub fn positive(&self) -> bool {
        self.face.is_multiple_of(2)
    }

    pub fn corners(&self) -> [[f32; 3]; 4] {
        let d = self.axis();
        let (u, v) = ((d + 1) % 3, (d + 2) % 3);
        let at = |du: f32, dv: f32| {
            let mut p = self.min;
            p[u] += du;
            p[v] += dv;
            p
        };
        [
            at(0.0, 0.0),
            at(self.size[u], 0.0),
            at(self.size[u], self.size[v]),
            at(0.0, self.size[v]),
        ]
    }

    pub fn max(&self) -> [f32; 3] {
        [
            self.min[0] + self.size[0],
            self.min[1] + self.size[1],
            self.min[2] + self.size[2],
        ]
    }

    pub fn is_clear(&self) -> bool {
        self.layer == RenderLayer::Translucent
    }
}

/// What one section turns into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreeQuad {
    pub corners: [[f32; 3]; 4],
    pub normal: [f32; 3],
    pub rgba: [u8; 4],
    pub layer: RenderLayer,
    pub ao: [u8; 4],
    pub emission: u8,
}

impl FreeQuad {
    pub fn corners(&self) -> [[f32; 3]; 4] {
        self.corners
    }
    pub fn is_clear(&self) -> bool {
        self.layer == RenderLayer::Translucent
    }
    pub fn face(&self) -> usize {
        let n = self.normal;
        let axis = if n[0].abs() >= n[1].abs() && n[0].abs() >= n[2].abs() {
            0
        } else if n[1].abs() >= n[2].abs() {
            1
        } else {
            2
        };
        axis * 2 + usize::from(n[axis] < 0.0)
    }
}
impl From<&Quad> for FreeQuad {
    fn from(q: &Quad) -> Self {
        let mut normal = [0.0; 3];
        normal[q.axis()] = if q.positive() { 1.0 } else { -1.0 };
        Self {
            corners: q.corners(),
            normal,
            rgba: q.rgba,
            layer: q.layer,
            ao: q.ao,
            emission: q.emission,
        }
    }
}

// Merge axis-aligned, coplanar fluid rectangles.
fn merge_fluid_faces(mut faces: Vec<FreeQuad>) -> Vec<FreeQuad> {
    for pass in 0..2 {
        let mut groups: FxHashMap<Vec<u32>, Vec<FreeQuad>> = FxHashMap::default();
        let mut untouched = Vec::new();
        for q in faces {
            let d = q.face() / 2;
            let axis = (d + 1 + pass) % 3;
            let other = (d + 2 - pass) % 3;
            let lo = |i| q.corners.iter().map(|p| p[i]).fold(f32::INFINITY, f32::min);
            let hi = |i| {
                q.corners
                    .iter()
                    .map(|p| p[i])
                    .fold(f32::NEG_INFINITY, f32::max)
            };
            if lo(d) != hi(d)
                || q.corners.iter().any(|p| {
                    (p[axis] != lo(axis) && p[axis] != hi(axis))
                        || (p[other] != lo(other) && p[other] != hi(other))
                })
            {
                untouched.push(q);
                continue;
            }
            let mut key = vec![
                q.face() as u32,
                lo(d).to_bits(),
                lo(other).to_bits(),
                hi(other).to_bits(),
                u32::from_le_bytes(q.rgba),
            ];
            key.extend(q.normal.map(f32::to_bits));
            groups.entry(key).or_default().push(q);
        }
        faces = untouched;
        for mut group in groups.into_values() {
            let d = group[0].face() / 2;
            let axis = (d + 1 + pass) % 3;
            group.sort_unstable_by(|a, b| {
                a.corners
                    .iter()
                    .map(|p| p[axis])
                    .fold(f32::INFINITY, f32::min)
                    .total_cmp(
                        &b.corners
                            .iter()
                            .map(|p| p[axis])
                            .fold(f32::INFINITY, f32::min),
                    )
            });
            let mut iter = group.into_iter();
            let mut current = iter.next().unwrap();
            for q in iter {
                let end = current
                    .corners
                    .iter()
                    .map(|p| p[axis])
                    .fold(f32::NEG_INFINITY, f32::max);
                let start = q
                    .corners
                    .iter()
                    .map(|p| p[axis])
                    .fold(f32::INFINITY, f32::min);
                if end == start {
                    let new_end = q
                        .corners
                        .iter()
                        .map(|p| p[axis])
                        .fold(f32::NEG_INFINITY, f32::max);
                    for p in &mut current.corners {
                        if p[axis] == end {
                            p[axis] = new_end;
                        }
                    }
                } else {
                    faces.push(current);
                    current = q;
                }
            }
            faces.push(current);
        }
    }
    faces
}

/// What one section turns into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub(crate) textures: Vec<(bool, bool, usize, TextureQuad)>,
    pub opaque: Vec<Quad>,
    pub clear: Vec<Quad>,
    pub free_opaque: Vec<FreeQuad>,
    pub free_clear: Vec<FreeQuad>,
    pub lod: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TextureAtlas {
    pub side: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextureQuad {
    pub atlas: std::sync::Arc<TextureAtlas>,
    pub uv: [[f32; 2]; 4],
    pub tint: [u8; 4],
    pub repeat_rect: Option<[f32; 4]>,
}

impl Mesh {
    pub fn quad_count(&self) -> usize {
        self.opaque.len() + self.clear.len() + self.free_opaque.len() + self.free_clear.len()
    }
}

/// Brightness of a face, so shapes read without real lighting.
pub const SHADE: [f32; 6] = [0.72, 0.72, 1.0, 0.5, 0.86, 0.86];

pub const MAX_LOD: u8 = 3;

/// Cells of a section at some `lod`, `n` per side.
struct Grid {
    n: usize,
    cells: Vec<BlockId>,
}

#[derive(Clone, Copy)]
struct MeshBlock {
    look: Look,
    fluid: Option<(Fluid, u8)>,
    is_water_or_lava: bool,
}

impl Grid {
    fn at(&self, x: usize, y: usize, z: usize) -> BlockId {
        self.cells[x + z * self.n + y * self.n * self.n]
    }
}

/// The block that stands for the `step³` blocks starting at `p`: the most
/// common visible one, so a thin wall does not vanish when seen from far.
fn representative(world: &World, p: IVec3, step: i32) -> BlockId {
    let mut best = BlockId::AIR;
    let mut best_n = 0;
    let mut seen: [(BlockId, u32); 8] = [(BlockId::AIR, 0); 8];
    let mut used = 0;
    for dy in 0..step {
        for dz in 0..step {
            for dx in 0..step {
                let b = world.get(p + IVec3::new(dx, dy, dz));
                if look(b).invisible {
                    continue;
                }
                let i = match seen[..used].iter().position(|(id, _)| *id == b) {
                    Some(i) => i,
                    None if used < seen.len() => {
                        seen[used] = (b, 0);
                        used += 1;
                        used - 1
                    }
                    None => continue,
                };
                seen[i].1 += 1;
                if seen[i].1 > best_n {
                    best_n = seen[i].1;
                    best = b;
                }
            }
        }
    }
    best
}

fn load_grid(world: &World, key: IVec3, lod: u8) -> Option<Grid> {
    let origin = key * 16;
    let mut cells = Box::new([BlockId::AIR; 4096]);
    let kind = world.read_section(key, &mut cells);
    if kind == SectionKind::Missing {
        return None;
    }
    if lod == 0 {
        return Some(Grid {
            n: 16,
            cells: match kind {
                SectionKind::Uniform(b) => vec![b; 4096],
                _ => cells.to_vec(),
            },
        });
    }
    let step = 1i32 << lod;
    let n = (16 / step) as usize;
    let mut out = Vec::with_capacity(n * n * n);
    for y in 0..n {
        for z in 0..n {
            for x in 0..n {
                let p = origin + IVec3::new(x as i32, y as i32, z as i32) * step;
                out.push(representative(world, p, step));
            }
        }
    }
    Some(Grid { n, cells: out })
}

/// Whether a face of full-cube `a` is seen when `b` is next to it.
/// Non-cubic neighbors (stairs, slabs, doors, fences...) never hide a full
/// cube's face.
fn exposed(a: &Look, b: &Look, b_is_cube: bool) -> bool {
    if a.invisible {
        return false;
    }
    if b.invisible || !b_is_cube {
        return true;
    }
    if b.alpha == 255 {
        return false;
    }
    // Next to something see-through: seen unless it is the same material
    // (water of two levels, leaves with different distances, glass and glass).
    a.alpha == 255 || a.rgb != b.rgb || a.alpha != b.alpha
}

fn rgba(l: &Look) -> [u8; 4] {
    [l.rgb[0], l.rgb[1], l.rgb[2], l.alpha]
}

fn push_box16(mesh: &mut Mesh, cell: IVec3, (lo, hi): Box16, color: [u8; 4]) {
    let x0 = cell.x as f32 + lo[0] as f32 / 16.0;
    let y0 = cell.y as f32 + lo[1] as f32 / 16.0;
    let z0 = cell.z as f32 + lo[2] as f32 / 16.0;
    let dx = (hi[0] - lo[0]) as f32 / 16.0;
    let dy = (hi[1] - lo[1]) as f32 / 16.0;
    let dz = (hi[2] - lo[2]) as f32 / 16.0;
    let faces = [
        ([x0 + dx, y0, z0], [0.0, dy, dz], 0u8), // +x
        ([x0, y0, z0], [0.0, dy, dz], 1u8),      // -x
        ([x0, y0 + dy, z0], [dx, 0.0, dz], 2u8), // +y
        ([x0, y0, z0], [dx, 0.0, dz], 3u8),      // -y
        ([x0, y0, z0 + dz], [dx, dy, 0.0], 4u8), // +z
        ([x0, y0, z0], [dx, dy, 0.0], 5u8),      // -z
    ];
    let target = if color[3] < 255 {
        &mut mesh.clear
    } else {
        &mut mesh.opaque
    };
    for (min, size, face) in faces {
        target.push(Quad {
            min,
            size,
            face,
            rgba: color,
            layer: if color[3] < 255 {
                RenderLayer::Translucent
            } else {
                RenderLayer::Solid
            },
            ao: [3; 4],
            emission: 0,
        });
    }
}

fn texture_tint(name: &str) -> [u8; 4] {
    let rgb = if cantera_core::blockstate::base_id(name).trim_start_matches("minecraft:") == "water"
    {
        [63, 118, 228]
    } else {
        cantera_core::shape::tint_of(name).map_or([255; 3], |(rgb, _)| rgb)
    };
    [rgb[0], rgb[1], rgb[2], 255]
}

/// Meshes the section at `key`. `lod` 0 is every block (including non-cubic
/// shapes like stairs, slabs, doors, fences and plants).
pub fn mesh_section(world: &World, key: IVec3, lod: u8) -> Mesh {
    mesh_section_impl(world, key, lod, true)
}

fn mesh_section_impl(world: &World, key: IVec3, lod: u8, merge_textured: bool) -> Mesh {
    let lod = lod.min(MAX_LOD);
    let mut mesh = Mesh {
        lod,
        ..Mesh::default()
    };
    let Some(grid) = load_grid(world, key, lod) else {
        return mesh;
    };
    let n = grid.n;
    let step = 1i32 << lod;
    let origin = key * 16;
    let mut blocks = FxHashMap::default();
    let mut block_of = |id: BlockId| {
        *blocks.entry(id).or_insert_with(|| {
            let mut block = MeshBlock {
                look: look(id),
                fluid: None,
                is_water_or_lava: false,
            };
            if lod == 0 && id != BlockId::AIR {
                let name = id.name();
                block.fluid = fluid_of(&name);
                block.is_water_or_lava = block.fluid.is_some()
                    && matches!(
                        cantera_core::blockstate::base_id(&name).trim_start_matches("minecraft:"),
                        "water" | "lava"
                    );
            }
            block
        })
    };
    let catalog = cantera_core::catalog::active();
    let baked = if lod == 0 { catalog.baked() } else { None };
    let default_models = std::cell::RefCell::new(FxHashMap::default());
    let default_model = |cache: &cantera_core::model::BakedCache, b: BlockId| {
        default_models
            .borrow_mut()
            .entry(b)
            .or_insert_with(|| {
                let name = b.name();
                if cantera_core::entity_model::entity_kind(&name).is_some() {
                    let model = cache.get_entity(&name, &Default::default());
                    if model.full_cube
                        && matches!(
                            cantera_core::entity_model::entity_kind(&name),
                            Some(
                                cantera_core::entity_model::EntityKind::Sign
                                    | cantera_core::entity_model::EntityKind::HangingSign
                            )
                        )
                    {
                        std::sync::Arc::new(cantera_core::model::BakedModel {
                            quads: Vec::new(),
                            boxes: Vec::new(),
                            occludes: [false; 6],
                            full_cube: false,
                            translucent_hint: false,
                        })
                    } else {
                        model
                    }
                } else {
                    cache.get(&name, 0)
                }
            })
            .clone()
    };
    let occlusion_models = std::cell::RefCell::new(FxHashMap::default());
    let occlusion_model = |cache: &cantera_core::model::BakedCache, b: BlockId| {
        occlusion_models
            .borrow_mut()
            .entry(b)
            .or_insert_with(|| {
                #[cfg(test)]
                OCCLUSION_LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                default_model(cache, b)
            })
            .clone()
    };
    let mut pending = Vec::new();
    let mut textured_water = Vec::new();
    let mut untextured_fluid: FxHashMap<BlockId, Vec<FreeQuad>> = FxHashMap::default();
    let mut images = FxHashMap::default();
    let mut shapes: FxHashMap<BlockId, Shape> = FxHashMap::default();
    let is_cube_cached = |shapes: &mut FxHashMap<BlockId, Shape>, b: BlockId| -> bool {
        if lod > 0 {
            return true;
        }
        if let Some(cache) = baked {
            return default_model(cache, b).full_cube;
        }
        matches!(
            shapes.entry(b).or_insert_with(|| shape_of(&b.name())),
            Shape::Cube
        )
    };
    // The block just outside a face of the section, for boundary cell (a, b).
    let outside = |face: usize, a: usize, b: usize| -> BlockId {
        let d = face / 2;
        let (u, v) = ((d + 1) % 3, (d + 2) % 3);
        let mut p = [0i32; 3];
        p[u] = a as i32 * step + step / 2;
        p[v] = b as i32 * step + step / 2;
        p[d] = if face.is_multiple_of(2) { 16 } else { -1 };
        world.get(origin + IVec3::from_array(p))
    };
    // Preload 18×18×18 full-occluder bitmask on the stack at lod == 0,
    // reading neighbor sections in bulk once instead of cell by cell.
    let mut ocl = [0u32; 18 * 18];
    if lod == 0 {
        for y in 0..16 {
            for z in 0..16 {
                let mut bits = 0u32;
                for x in 0..16 {
                    let b = grid.at(x, y, z);
                    if b != BlockId::AIR
                        && !block_of(b).look.invisible
                        && is_cube_cached(&mut shapes, b)
                    {
                        bits |= 1 << (x + 1);
                    }
                }
                ocl[(y + 1) * 18 + (z + 1)] |= bits;
            }
        }
        let mut n_cells = [BlockId::AIR; 4096];
        for dy in -1..=1i32 {
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let kind = world.read_section(key + IVec3::new(dx, dy, dz), &mut n_cells);
                    let uniform = match kind {
                        SectionKind::Missing => continue,
                        SectionKind::Uniform(b) => Some(b),
                        _ => None,
                    };
                    let (yr, oy0) = match dy {
                        -1 => (15..16, 0usize),
                        0 => (0..16, 1),
                        _ => (0..1, 17),
                    };
                    let (zr, oz0) = match dz {
                        -1 => (15..16, 0usize),
                        0 => (0..16, 1),
                        _ => (0..1, 17),
                    };
                    let (xr, ox0) = match dx {
                        -1 => (15..16, 0usize),
                        0 => (0..16, 1),
                        _ => (0..1, 17),
                    };
                    if let Some(b) = uniform {
                        if b != BlockId::AIR
                            && !block_of(b).look.invisible
                            && is_cube_cached(&mut shapes, b)
                        {
                            let mut bits = 0u32;
                            for (xi, _) in xr.clone().enumerate() {
                                bits |= 1 << (ox0 + xi);
                            }
                            for (yi, _) in yr.enumerate() {
                                let oy = oy0 + yi;
                                for (zi, _) in zr.clone().enumerate() {
                                    let oz = oz0 + zi;
                                    ocl[oy * 18 + oz] |= bits;
                                }
                            }
                        }
                        continue;
                    }
                    for (yi, y) in yr.enumerate() {
                        let oy = oy0 + yi;
                        for (zi, z) in zr.clone().enumerate() {
                            let oz = oz0 + zi;
                            let row_base = (y * 16 + z) * 16;
                            let mut bits = 0u32;
                            for (xi, x) in xr.clone().enumerate() {
                                let b = n_cells[row_base + x];
                                if b != BlockId::AIR
                                    && !block_of(b).look.invisible
                                    && is_cube_cached(&mut shapes, b)
                                {
                                    bits |= 1 << (ox0 + xi);
                                }
                            }
                            ocl[oy * 18 + oz] |= bits;
                        }
                    }
                }
            }
        }
    }
    #[inline]
    fn ocl_at(ocl: &[u32; 18 * 18], p: IVec3) -> bool {
        let x = (p.x + 1) as usize;
        let y = (p.y + 1) as usize;
        let z = (p.z + 1) as usize;
        (ocl[y * 18 + z] >> x) & 1 != 0
    }

    let mut mask: Vec<Option<(BlockId, [u8; 4])>> = vec![None; n * n];
    for face in 0..6usize {
        let d = face / 2;
        let positive = face % 2 == 0;
        let (u, v) = ((d + 1) % 3, (d + 2) % 3);
        let dir = if positive { 1i32 } else { -1i32 };
        const CORNER_SIGNS: [(i32, i32); 4] = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
        for s in 0..n {
            for b in 0..n {
                for a in 0..n {
                    let mut c = [0usize; 3];
                    c[d] = s;
                    c[u] = a;
                    c[v] = b;
                    let here = grid.at(c[0], c[1], c[2]);
                    if here == BlockId::AIR {
                        mask[a + b * n] = None;
                        continue;
                    }
                    let block = block_of(here);
                    let lh = block.look;
                    if lh.invisible || block.is_water_or_lava || !is_cube_cached(&mut shapes, here)
                    {
                        mask[a + b * n] = None;
                        continue;
                    }
                    let inside = if positive { s + 1 < n } else { s > 0 };
                    let next = if inside {
                        let mut e = c;
                        if positive {
                            e[d] += 1;
                        } else {
                            e[d] -= 1;
                        }
                        grid.at(e[0], e[1], e[2])
                    } else {
                        outside(face, a, b)
                    };
                    let ln = block_of(next).look;
                    let next_cube = if let Some(cache) = baked {
                        !ln.invisible && occlusion_model(cache, next).occludes[face ^ 1]
                    } else {
                        is_cube_cached(&mut shapes, next)
                    };
                    if exposed(&lh, &ln, next_cube) {
                        let ao = if lod == 0 {
                            let mut n_pos = IVec3::new(c[0] as i32, c[1] as i32, c[2] as i32);
                            n_pos[d] += dir;
                            let mut ao = [3u8; 4];
                            for (i, &(su, sv)) in CORNER_SIGNS.iter().enumerate() {
                                let mut p_s1 = n_pos;
                                p_s1[u] += su;
                                let mut p_s2 = n_pos;
                                p_s2[v] += sv;
                                let mut p_c = p_s1;
                                p_c[v] += sv;
                                ao[i] = vertex_ao(
                                    ocl_at(&ocl, p_s1),
                                    ocl_at(&ocl, p_s2),
                                    ocl_at(&ocl, p_c),
                                );
                            }
                            ao
                        } else {
                            [3; 4]
                        };
                        mask[a + b * n] = Some((here, ao));
                    } else {
                        mask[a + b * n] = None;
                    }
                }
            }
            // Merge equal neighbours into rectangles.
            for b in 0..n {
                let mut a = 0;
                while a < n {
                    let Some((id, ao)) = mask[a + b * n] else {
                        a += 1;
                        continue;
                    };
                    let mut w = 1;
                    while a + w < n && mask[a + w + b * n] == Some((id, ao)) {
                        w += 1;
                    }
                    let mut h = 1;
                    'grow: while b + h < n {
                        for k in 0..w {
                            if mask[a + k + (b + h) * n] != Some((id, ao)) {
                                break 'grow;
                            }
                        }
                        h += 1;
                    }
                    for j in 0..h {
                        for k in 0..w {
                            mask[a + k + (b + j) * n] = None;
                        }
                    }
                    let mut min = [origin.x as f32, origin.y as f32, origin.z as f32];
                    min[d] += ((s as i32 + i32::from(positive)) * step) as f32;
                    min[u] += (a as i32 * step) as f32;
                    min[v] += (b as i32 * step) as f32;
                    let mut size = [0.0f32; 3];
                    size[u] = (w as i32 * step) as f32;
                    size[v] = (h as i32 * step) as f32;
                    let quad = Quad {
                        min,
                        size,
                        face: face as u8,
                        layer: baked
                            .and_then(|cache| {
                                cache
                                    .get(&id.name(), 0)
                                    .quads
                                    .iter()
                                    .find(|q| q.cull.is_some_and(|f| f.index() == face))
                                    .map(|q| q.layer)
                            })
                            .unwrap_or_else(|| {
                                if block_of(id).look.alpha < 255 {
                                    RenderLayer::Translucent
                                } else {
                                    RenderLayer::Solid
                                }
                            }),
                        rgba: baked
                            .and_then(|cache| {
                                let model = cache.get(&id.name(), 0);
                                model
                                    .quads
                                    .iter()
                                    .find(|q| q.cull.is_some_and(|f| f.index() == face))
                                    .and_then(|q| cache.texture_color(&q.texture))
                            })
                            .unwrap_or_else(|| rgba(&block_of(id).look)),
                        ao,
                        emission: cantera_core::blocks::block_emission(&id.name()),
                    };
                    if let Some(cache) = baked {
                        let model = cache.get(&id.name(), 0);
                        if let Some(q) = model
                            .quads
                            .iter()
                            .find(|q| q.cull.is_some_and(|f| f.index() == face))
                        {
                            let image = images
                                .entry(q.texture.to_string())
                                .or_insert_with(|| cache.texture_image(&q.texture));
                            if image.is_some() {
                                let corners = quad.corners();
                                let uv = corners.map(|corner| {
                                    let u_high = corner[u] > quad.min[u];
                                    let v_high = corner[v] > quad.min[v];
                                    let vertex = q
                                        .pos
                                        .iter()
                                        .position(|p| {
                                            (p[u] > 0.5) == u_high && (p[v] > 0.5) == v_high
                                        })
                                        .unwrap_or(0);
                                    q.uv[vertex]
                                });
                                let repeat =
                                    q.uv.iter()
                                        .all(|p| p.iter().all(|v| *v == 0.0 || *v == 1.0));
                                let uv = if repeat {
                                    let base = uv[0];
                                    let du = [uv[1][0] - base[0], uv[1][1] - base[1]];
                                    let dv = [uv[3][0] - base[0], uv[3][1] - base[1]];
                                    [
                                        base,
                                        [base[0] + du[0] * w as f32, base[1] + du[1] * w as f32],
                                        [
                                            base[0] + du[0] * w as f32 + dv[0] * h as f32,
                                            base[1] + du[1] * w as f32 + dv[1] * h as f32,
                                        ],
                                        [base[0] + dv[0] * h as f32, base[1] + dv[1] * h as f32],
                                    ]
                                } else {
                                    uv
                                };
                                let tint = if q.tint.is_some() {
                                    texture_tint(&id.name())
                                } else {
                                    [255; 4]
                                };
                                let clear = quad.is_clear();
                                let index = if clear {
                                    mesh.clear.len()
                                } else {
                                    mesh.opaque.len()
                                };
                                pending.push((
                                    false,
                                    clear,
                                    index,
                                    q.texture.to_string(),
                                    uv,
                                    tint,
                                    repeat,
                                ));
                            }
                        }
                    }
                    if quad.is_clear() {
                        mesh.clear.push(quad);
                    } else {
                        mesh.opaque.push(quad);
                    }
                    a += w;
                }
            }
        }
    }
    let fluid_neighbors = std::cell::RefCell::new(FxHashMap::default());
    // Emit non-cubic shapes (stairs, slabs, doors, fences, plants...) at LOD 0.
    if lod == 0 {
        for y in 0..n {
            for z in 0..n {
                for x in 0..n {
                    let here = grid.at(x, y, z);
                    if here == BlockId::AIR {
                        continue;
                    }
                    let block = block_of(here);
                    let lh = block.look;
                    let cell = origin + IVec3::new(x as i32, y as i32, z as i32);
                    if let Some((fluid, level)) = block.fluid {
                        // The common case is an interior cell of a uniform fluid.
                        if block.is_water_or_lava
                            && [
                                IVec3::X,
                                IVec3::NEG_X,
                                IVec3::Y,
                                IVec3::NEG_Y,
                                IVec3::Z,
                                IVec3::NEG_Z,
                            ]
                            .into_iter()
                            .all(|offset| {
                                let p = IVec3::new(x as i32, y as i32, z as i32) + offset;
                                let id = if p.min_element() >= 0 && p.max_element() < n as i32 {
                                    grid.at(p.x as usize, p.y as usize, p.z as usize)
                                } else {
                                    world.get(origin + p)
                                };
                                id == here
                            })
                        {
                            continue;
                        }
                        let name = here.name();
                        for q in mesh_fluid(fluid, level, |offset| {
                            let neighbor = world.get(cell + offset);
                            let (f, solid) = *fluid_neighbors
                                .borrow_mut()
                                .entry(neighbor)
                                .or_insert_with(|| {
                                    let f = fluid_of(&neighbor.name());
                                    let solid = if let Some(cache) = baked {
                                        default_model(cache, neighbor).occludes.iter().all(|v| *v)
                                            && !look(neighbor).invisible
                                    } else {
                                        !look(neighbor).invisible
                                            && look(neighbor).alpha == 255
                                            && matches!(shape_of(&neighbor.name()), Shape::Cube)
                                            && f.is_none()
                                    };
                                    (f, solid)
                                });
                            f.map(|(f, l)| (f, l, solid)).or_else(|| {
                                solid.then_some((
                                    if fluid == Fluid::Water {
                                        Fluid::Lava
                                    } else {
                                        Fluid::Water
                                    },
                                    0,
                                    true,
                                ))
                            })
                        }) {
                            let fallback = block_of(
                                BlockId::parse(if fluid == Fluid::Water {
                                    "water"
                                } else {
                                    "lava"
                                })
                                .unwrap(),
                            )
                            .look;
                            let color = baked
                                .and_then(|cache| cache.texture_color(&q.texture))
                                .unwrap_or_else(|| rgba(&fallback));
                            let free = FreeQuad {
                                corners: q.pos.map(|p| {
                                    [
                                        p[0] + cell.x as f32,
                                        p[1] + cell.y as f32,
                                        p[2] + cell.z as f32,
                                    ]
                                }),
                                normal: q.normal,
                                rgba: color,
                                layer: q.layer,
                                ao: [3; 4],
                                emission: if fluid == Fluid::Water { 0 } else { 15 },
                            };
                            let clear = free.is_clear();
                            let index = if clear {
                                mesh.free_clear.len()
                            } else {
                                mesh.free_opaque.len()
                            };
                            let mut merged_candidate = false;
                            if let Some(cache) = baked {
                                let image = images
                                    .entry(q.texture.to_string())
                                    .or_insert_with(|| cache.texture_image(&q.texture));
                                if image.is_some() {
                                    let tint = if q.tint.is_some() {
                                        texture_tint("minecraft:water")
                                    } else {
                                        [255; 4]
                                    };
                                    if fluid == Fluid::Water && clear && merge_textured {
                                        textured_water.push((
                                            free,
                                            q.texture.to_string(),
                                            q.uv,
                                            tint,
                                        ));
                                        merged_candidate = true;
                                    } else {
                                        pending.push((
                                            true,
                                            clear,
                                            index,
                                            q.texture.to_string(),
                                            q.uv,
                                            tint,
                                            false,
                                        ));
                                    }
                                }
                            }
                            if merged_candidate {
                                continue;
                            }
                            if baked.is_none() && clear {
                                untextured_fluid.entry(here).or_default().push(free);
                            } else if clear {
                                mesh.free_clear.push(free);
                            } else {
                                mesh.free_opaque.push(free);
                            }
                        }
                        if matches!(
                            cantera_core::blockstate::base_id(&name)
                                .trim_start_matches("minecraft:"),
                            "water" | "lava" | "bubble_column"
                        ) {
                            continue;
                        }
                    }
                    if lh.invisible {
                        continue;
                    }
                    if let Some(cache) = baked {
                        let cell = origin + IVec3::new(x as i32, y as i32, z as i32);
                        let seed = ((i64::from(cell.x).wrapping_mul(3129871))
                            ^ (i64::from(cell.z).wrapping_mul(116129781))
                            ^ i64::from(cell.y)) as u64;
                        let name = here.name();
                        let model = if cantera_core::entity_model::entity_kind(&name).is_some() {
                            if let Some(nbt) = world.entity(cell) {
                                let data = cantera_core::entity_model::EntityData::from_nbt(
                                    nbt,
                                    cantera_core::version::latest().data_version,
                                );
                                cache.get_entity(&name, &data)
                            } else {
                                default_model(cache, here)
                            }
                        } else {
                            cache.get(&name, seed)
                        };
                        if model.full_cube {
                            continue;
                        }
                        let dirs = [
                            IVec3::X,
                            IVec3::NEG_X,
                            IVec3::Y,
                            IVec3::NEG_Y,
                            IVec3::Z,
                            IVec3::NEG_Z,
                        ];
                        for q in &model.quads {
                            if let Some(face) = q.cull {
                                let neighbor = world.get(cell + dirs[face.index()]);
                                if !look(neighbor).invisible
                                    && default_model(cache, neighbor).occludes[face.index() ^ 1]
                                {
                                    continue;
                                }
                            }
                            let mut color =
                                cache.texture_color(&q.texture).unwrap_or_else(|| rgba(&lh));
                            if q.tint.is_some() {
                                for (c, tint) in color[..3].iter_mut().zip(texture_tint(&name)) {
                                    *c = (u16::from(*c) * u16::from(tint) / 255) as u8;
                                }
                            }
                            let free = FreeQuad {
                                corners: q.pos.map(|p| {
                                    [
                                        p[0] + cell.x as f32,
                                        p[1] + cell.y as f32,
                                        p[2] + cell.z as f32,
                                    ]
                                }),
                                normal: q.normal,
                                rgba: color,
                                layer: q.layer,
                                ao: [3; 4],
                                emission: cantera_core::blocks::block_emission(&name),
                            };
                            let image = images
                                .entry(q.texture.to_string())
                                .or_insert_with(|| cache.texture_image(&q.texture));
                            let textured = image.is_some();
                            let clear = free.is_clear();
                            let index = if clear {
                                mesh.free_clear.len()
                            } else {
                                mesh.free_opaque.len()
                            };
                            if textured {
                                pending.push((
                                    true,
                                    clear,
                                    index,
                                    q.texture.to_string(),
                                    q.uv,
                                    if q.tint.is_some() {
                                        texture_tint(&name)
                                    } else {
                                        [255; 4]
                                    },
                                    false,
                                ));
                            }
                            if clear {
                                mesh.free_clear.push(free);
                            } else {
                                mesh.free_opaque.push(free);
                            }
                        }
                        continue;
                    }
                    let shape = shapes
                        .entry(here)
                        .or_insert_with(|| shape_of(&here.name()))
                        .clone();
                    let cell = origin + IVec3::new(x as i32, y as i32, z as i32);
                    let color = rgba(&lh);
                    match shape {
                        Shape::Cube => {}
                        Shape::Boxes(boxes) => {
                            for b16 in boxes {
                                push_box16(&mut mesh, cell, b16, color);
                            }
                        }
                        Shape::Cross => {
                            push_box16(&mut mesh, cell, ([2, 0, 7], [14, 14, 9]), color);
                            push_box16(&mut mesh, cell, ([7, 0, 2], [9, 14, 14]), color);
                        }
                    }
                }
            }
        }
    }
    for faces in untextured_fluid.into_values() {
        mesh.free_clear.extend(merge_fluid_faces(faces));
    }
    // Keep the UV mapping and original dimensions in the key: adjacent faces
    // may only repeat when their texture orientation and corner heights agree.
    let mut groups: FxHashMap<(String, [u8; 4], Vec<u32>), Vec<FreeQuad>> = FxHashMap::default();
    for (face, key, uv, tint) in textured_water {
        let mut signature = Vec::new();
        for axis in 0..3 {
            let lo = face
                .corners
                .iter()
                .map(|p| p[axis])
                .fold(f32::INFINITY, f32::min);
            let hi = face
                .corners
                .iter()
                .map(|p| p[axis])
                .fold(f32::NEG_INFINITY, f32::max);
            signature.push((hi - lo).to_bits());
        }
        signature.push(face.face() as u32);
        signature.extend(face.normal.map(f32::to_bits));
        for point in face.corners {
            for axis in 0..3 {
                signature.push((point[axis] - face.corners[0][axis]).to_bits());
            }
        }
        for point in uv {
            signature.extend(point.map(f32::to_bits));
        }
        groups.entry((key, tint, signature)).or_default().push(face);
    }
    for ((key, tint, signature), faces) in groups {
        let original = faces[0];
        let uv: [[f32; 2]; 4] = std::array::from_fn(|i| {
            [
                f32::from_bits(signature[19 + i * 2]),
                f32::from_bits(signature[20 + i * 2]),
            ]
        });
        for face in merge_fluid_faces(faces) {
            let index = mesh.free_clear.len();
            let merged = face != original
                && face.corners.iter().zip(original.corners).any(|(a, b)| {
                    (0..3).any(|axis| {
                        (a[axis] - face.corners[0][axis]).abs()
                            != (b[axis] - original.corners[0][axis]).abs()
                    })
                });
            let mapped = if merged {
                face.corners.map(|p| {
                    let mut result = uv[0];
                    for i in [1, 3] {
                        let delta = std::array::from_fn::<_, 3, _>(|axis| {
                            original.corners[i][axis] - original.corners[0][axis]
                        });
                        let length = delta.iter().map(|x| x * x).sum::<f32>();
                        if length > 0.0 {
                            let factor = (0..3)
                                .map(|axis| (p[axis] - face.corners[0][axis]) * delta[axis])
                                .sum::<f32>()
                                / length;
                            for c in 0..2 {
                                result[c] += factor * (uv[i][c] - uv[0][c]);
                            }
                        }
                    }
                    result
                })
            } else {
                uv
            };
            pending.push((true, true, index, key.clone(), mapped, tint, merged));
            mesh.free_clear.push(face);
        }
    }
    if !pending.is_empty() {
        let tiles: Vec<_> = images
            .into_iter()
            .filter_map(|(key, image)| {
                image.map(|image| {
                    let texture = cantera_core::mesh::Texture {
                        width: image.width(),
                        height: image.height(),
                        rgba: image.pixels().map(|p| p.0).collect(),
                    };
                    (key, texture)
                })
            })
            .collect();
        let atlases = match cantera_core::atlas::Atlas::try_build_with_max(
            tiles.clone(),
            cantera_core::atlas::MAX_SIDE,
        ) {
            Ok(atlas) => vec![atlas],
            Err(_) => tiles
                .into_iter()
                .map(|tile| cantera_core::atlas::Atlas::build(vec![tile]))
                .collect(),
        };
        let mut slots = FxHashMap::default();
        for atlas in atlases {
            let keys: Vec<_> = pending
                .iter()
                .filter_map(|(_, _, _, key, _, _, _)| atlas.uv(key).map(|rect| (key.clone(), rect)))
                .collect();
            let image = std::sync::Arc::new(TextureAtlas {
                side: atlas.side,
                rgba: atlas.rgba,
            });
            for (key, rect) in keys {
                slots.insert(key, (image.clone(), rect));
            }
        }
        mesh.textures = pending
            .into_iter()
            .map(|(free, clear, index, key, uv, tint, repeat)| {
                let (atlas, rect) = &slots[&key];
                let uv = if repeat {
                    uv
                } else {
                    uv.map(|p| {
                        [
                            rect[0] + p[0] * (rect[2] - rect[0]),
                            rect[1] + p[1] * (rect[3] - rect[1]),
                        ]
                    })
                };
                (
                    free,
                    clear,
                    index,
                    TextureQuad {
                        atlas: atlas.clone(),
                        uv,
                        tint,
                        repeat_rect: repeat.then_some(*rect),
                    },
                )
            })
            .collect();
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::{Cuboid, IBox, Pattern};

    fn textured_water_fixture() -> (tempfile::TempDir, World) {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let mut zip =
            zip::ZipWriter::new(std::fs::File::create(dir.path().join("client.jar")).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("version.json", options).unwrap();
        zip.write_all(br#"{"id":"1.21.11","world_version":4671}"#)
            .unwrap();
        for name in ["water_still", "water_flow"] {
            let mut png = Vec::new();
            {
                let mut enc = png::Encoder::new(&mut png, 4, 4);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                let pixels: Vec<u8> = (0..16)
                    .flat_map(|i| [30 + i * 9, 80 + i * 4, 180, 160])
                    .collect();
                enc.write_header()
                    .unwrap()
                    .write_image_data(&pixels)
                    .unwrap();
            }
            zip.start_file(
                format!("assets/minecraft/textures/block/{name}.png"),
                options,
            )
            .unwrap();
            zip.write_all(&png).unwrap();
        }
        zip.finish().unwrap();
        let catalog = cantera_core::catalog::BlockCatalog::from_client(
            &[dir.path().join("client.jar")],
            &[],
            &cantera_core::NoReport,
        )
        .unwrap();
        cantera_core::catalog::install(catalog);
        let mut world = World::new();
        cube(&mut world, IVec3::ZERO, IVec3::new(7, 1, 7), "water");
        (dir, world)
    }

    #[test]
    fn full_cube_occlusion_reuses_models_within_a_section() {
        use std::io::Write;
        const CHILD: &str = "CANTERA_OCCLUSION_CACHE_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "mesh::tests::full_cube_occlusion_reuses_models_within_a_section",
                ])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut zip =
            zip::ZipWriter::new(std::fs::File::create(dir.path().join("client.jar")).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (path, contents) in [
            ("version.json", r#"{"id":"1.21.11","world_version":4671}"#),
            (
                "assets/minecraft/blockstates/stone.json",
                r#"{"variants":{"":{"model":"block/stone"}}}"#,
            ),
            (
                "assets/minecraft/models/block/stone.json",
                r##"{"textures":{"all":"block/stone"},"elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{"east":{"texture":"#all","cullface":"east"},"west":{"texture":"#all","cullface":"west"},"up":{"texture":"#all","cullface":"up"},"down":{"texture":"#all","cullface":"down"},"south":{"texture":"#all","cullface":"south"},"north":{"texture":"#all","cullface":"north"}}}]}"##,
            ),
        ] {
            zip.start_file(path, options).unwrap();
            zip.write_all(contents.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let catalog = cantera_core::catalog::BlockCatalog::from_client(
            &[dir.path().join("client.jar")],
            &[],
            &cantera_core::NoReport,
        )
        .unwrap();
        cantera_core::catalog::install(catalog);
        let mut world = World::new();
        cube(&mut world, IVec3::ZERO, IVec3::splat(15), "stone");
        OCCLUSION_LOOKUPS.store(0, std::sync::atomic::Ordering::Relaxed);
        let mesh = mesh_section(&world, IVec3::ZERO, 0);
        assert_eq!(mesh.opaque.len(), 6);
        assert!(OCCLUSION_LOOKUPS.load(std::sync::atomic::Ordering::Relaxed) <= 1);
    }

    #[test]
    fn textured_water_merge_preserves_pixels() {
        const CHILD: &str = "CANTERA_TEXTURED_WATER_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "mesh::tests::textured_water_merge_preserves_pixels",
                ])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let (_dir, world) = textured_water_fixture();
        let original = mesh_section_impl(&world, IVec3::ZERO, 0, false);
        let merged = mesh_section_impl(&world, IVec3::ZERO, 0, true);
        cantera_core::catalog::install(cantera_core::catalog::BlockCatalog::bundled());
        assert!(merged.textures.iter().any(|t| t.3.repeat_rect.is_some()));
        let cam = crate::view::camera(
            &crate::view::View::Free {
                eye: glam::Vec3::new(14.37, 12.73, 17.19),
                target: glam::Vec3::new(4.0, 1.0, 4.0),
                fov_deg: 45.0,
            },
            &IBox::new(IVec3::ZERO, IVec3::new(7, 1, 7)),
            64,
            64,
        );
        let render = |m: &Mesh| {
            let quads = m.free_clear.iter().collect::<Vec<_>>();
            let mut textures = vec![None; quads.len()];
            for (free, clear, index, texture) in &m.textures {
                if *free && *clear {
                    textures[*index] = Some(texture);
                }
            }
            crate::raster::render_cpu(
                &quads,
                &textures,
                &cam,
                &crate::Options {
                    background: [10, 20, 30, 255],
                    ssaa: 1,
                    ..crate::Options::default()
                },
            )
        };
        let a = render(&original);
        let b = render(&merged);
        let diff: Vec<_> = a
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.rgba.as_chunks::<4>().0.iter())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .collect();
        assert!(
            diff.is_empty(),
            "differences {} first {:?}",
            diff.len(),
            &diff[..diff.len().min(12)]
        );
        assert!(merged.quad_count() * 4 < original.quad_count());
        let gpu_render = |m: &Mesh| {
            let quads = m.free_clear.iter().collect::<Vec<_>>();
            let mut textures = vec![None; quads.len()];
            for (free, clear, index, texture) in &m.textures {
                if *free && *clear {
                    textures[*index] = Some(texture);
                }
            }
            let opts = crate::Options {
                width: 64,
                height: 64,
                ssaa: 1,
                background: [10, 20, 30, 255],
                ..Default::default()
            };
            crate::gpu::GpuState::default().render(
                &crate::Scene::new(),
                &quads,
                &textures,
                &cam,
                &opts,
            )
        };
        match (gpu_render(&original), gpu_render(&merged)) {
            (Ok(a), Ok(b)) => {
                let difference: u32 = a
                    .rgba
                    .iter()
                    .zip(&b.rgba)
                    .map(|(&a, &b)| u32::from(a.abs_diff(b)))
                    .sum();
                assert!(difference < 64, "GPU channel difference: {difference}");
            }
            (Err(e), _)
                if e.starts_with("no graphics adapter found")
                    || e.starts_with("could not open the adapter") => {}
            (_, Err(e))
                if e.starts_with("no graphics adapter found")
                    || e.starts_with("could not open the adapter") => {}
            (a, b) => panic!("GPU rendering failed: {:?}, {:?}", a.err(), b.err()),
        }
    }

    #[test]
    fn water_merge_preserves_pixels() {
        let mut faces = Vec::new();
        for x in 0..4 {
            for z in 0..4 {
                faces.push(FreeQuad::from(&Quad {
                    min: [x as f32, 8.0 / 9.0, z as f32],
                    size: [1.0, 0.0, 1.0],
                    face: 2,
                    rgba: [45, 90, 220, 128],
                    layer: RenderLayer::Translucent,
                    ao: [3; 4],
                    emission: 0,
                }));
            }
        }
        let merged = merge_fluid_faces(faces.clone());
        assert_eq!(merged.len(), 1);
        let cam = crate::view::camera(
            &crate::view::View::Top,
            &IBox::new(IVec3::ZERO, IVec3::new(3, 0, 3)),
            73,
            71,
        );
        let render = |qs: &[FreeQuad]| {
            crate::raster::render_cpu(
                &qs.iter().collect::<Vec<_>>(),
                &vec![None; qs.len()],
                &cam,
                &crate::Options {
                    background: [10, 20, 30, 255],
                    ssaa: 1,
                    ..crate::Options::default()
                },
            )
        };
        assert_eq!(render(&faces), render(&merged));
    }

    fn block(n: &str) -> BlockId {
        BlockId::parse(n).unwrap()
    }

    fn cube(w: &mut World, lo: IVec3, hi: IVec3, b: &str) {
        w.fill(&Cuboid(IBox::new(lo, hi)), &Pattern::Block(block(b)));
    }

    fn area(m: &Mesh) -> i64 {
        m.opaque
            .iter()
            .chain(&m.clear)
            .map(|q| {
                let d = q.axis();
                let (u, v) = ((d + 1) % 3, (d + 2) % 3);
                (q.size[u] * q.size[v]).round() as i64
            })
            .sum()
    }

    #[test]
    fn biome_texture_multipliers_are_not_block_average_colors() {
        assert_eq!(texture_tint("minecraft:oak_leaves"), [119, 171, 47, 255]);
        assert_eq!(texture_tint("minecraft:fern"), [145, 189, 89, 255]);
        assert_eq!(
            texture_tint("minecraft:water[level=0]"),
            [63, 118, 228, 255]
        );
    }

    #[test]
    #[ignore = "requires CANTERA_TEST_JAR"]
    fn real_client_water_sign_and_stone_geometry() {
        let jar = std::env::var_os("CANTERA_TEST_JAR").expect("CANTERA_TEST_JAR");
        let catalog = cantera_core::catalog::BlockCatalog::from_client(
            &[std::path::PathBuf::from(jar)],
            &[],
            &cantera_core::NoReport,
        )
        .unwrap();
        cantera_core::catalog::install(catalog);
        let mut world = World::new();
        cube(&mut world, IVec3::ZERO, IVec3::new(3, 0, 3), "stone");
        cube(
            &mut world,
            IVec3::new(0, 1, 0),
            IVec3::new(0, 1, 0),
            "water[level=0]",
        );
        cube(
            &mut world,
            IVec3::new(1, 1, 0),
            IVec3::new(1, 1, 0),
            "oak_stairs[facing=east,half=bottom,waterlogged=true]",
        );
        cube(
            &mut world,
            IVec3::new(3, 1, 3),
            IVec3::new(3, 1, 3),
            "oak_sign[rotation=0]",
        );
        let mesh = mesh_section(&world, IVec3::ZERO, 0);
        assert!(mesh.free_clear.iter().any(|q| q
            .corners
            .iter()
            .any(|p| (p[1] - (1.0 + 8.0 / 9.0)).abs() < 0.001)));
        assert!(mesh.free_opaque.iter().any(|q| q
            .corners
            .iter()
            .any(|p| p[0] > 1.0 && p[0] <= 2.0 && p[1] > 1.0)));
        assert!(!mesh
            .opaque
            .iter()
            .any(|q| q.min[0] >= 3.0 && q.min[1] >= 1.0 && q.min[2] >= 3.0));
        assert!(mesh.opaque.iter().any(|q| q.face == 2
            && q.min[1] == 1.0
            && q.min[0] <= 3.0
            && q.max()[0] >= 4.0
            && q.min[2] <= 3.0
            && q.max()[2] >= 4.0));
        assert!(mesh
            .textures
            .iter()
            .any(|(free, _, _, t)| !free && t.repeat_rect.is_some()));
    }

    #[test]
    fn a_full_section_is_six_quads() {
        let mut w = World::new();
        cube(&mut w, IVec3::ZERO, IVec3::splat(15), "stone");
        let m = mesh_section(&w, IVec3::ZERO, 0);
        assert_eq!(m.opaque.len(), 6);
        assert_eq!(area(&m), 6 * 256);
        assert!(m.clear.is_empty());
    }

    #[test]
    fn hidden_faces_between_neighbours_are_dropped() {
        let mut w = World::new();
        cube(&mut w, IVec3::ZERO, IVec3::new(31, 15, 15), "stone");
        let a = mesh_section(&w, IVec3::ZERO, 0);
        let b = mesh_section(&w, IVec3::X, 0);
        // The +x face of the first and the -x face of the second are inside.
        assert_eq!(a.opaque.len(), 5);
        assert_eq!(b.opaque.len(), 5);
    }

    #[test]
    fn different_blocks_do_not_merge_and_area_is_right() {
        let mut w = World::new();
        cube(&mut w, IVec3::ZERO, IVec3::new(7, 0, 15), "stone");
        cube(&mut w, IVec3::new(8, 0, 0), IVec3::new(15, 0, 15), "dirt");
        let m = mesh_section(&w, IVec3::ZERO, 0);
        let top = m.opaque.iter().filter(|q| q.face == 2).count();
        assert_eq!(top, 2);
        // Top and bottom 2 x 256, four sides 16 wide and 1 tall.
        assert_eq!(area(&m), 2 * 256 + 2 * 16 + 2 * 16);
    }

    #[test]
    fn glass_is_clear_and_does_not_hide_what_is_behind() {
        let mut w = World::new();
        cube(&mut w, IVec3::ZERO, IVec3::new(3, 3, 3), "stone");
        cube(&mut w, IVec3::new(4, 0, 0), IVec3::new(7, 3, 3), "glass");
        let m = mesh_section(&w, IVec3::ZERO, 0);
        // The stone face touching glass is still drawn.
        assert!(m.opaque.iter().any(|q| q.face == 0 && q.min[0] == 4.0));
        assert!(m.clear.iter().all(|q| q.rgba[3] < 255));
        // The glass face against the stone is hidden by it.
        assert!(!m.clear.iter().any(|q| q.face == 1 && q.min[0] == 4.0));
        // Two glass blocks side by side hide each other's faces.
        let mut w2 = World::new();
        cube(&mut w2, IVec3::ZERO, IVec3::new(1, 0, 0), "glass");
        assert_eq!(mesh_section(&w2, IVec3::ZERO, 0).clear.len(), 6);
    }

    #[test]
    fn same_material_with_different_states_hides_its_inner_faces() {
        let mut w = World::new();
        w.set(IVec3::ZERO, BlockId::parse("water[level=0]").unwrap());
        w.set(
            IVec3::new(1, 0, 0),
            BlockId::parse("water[level=3]").unwrap(),
        );
        assert_eq!(mesh_section(&w, IVec3::ZERO, 0).free_clear.len(), 10);
        // Water against glass: two different materials, both faces drawn.
        let mut w = World::new();
        w.set(IVec3::ZERO, BlockId::parse("water").unwrap());
        w.set(IVec3::new(1, 0, 0), BlockId::parse("glass").unwrap());
        let m = mesh_section(&w, IVec3::ZERO, 0);
        assert_eq!(m.clear.len() + m.free_clear.len(), 12);
    }

    #[test]
    fn leaves_ice_and_tinted_glass_are_see_through_but_stone_is_not() {
        for (name, clear) in [
            ("oak_leaves", true),
            ("ice", true),
            ("blue_ice", true),
            ("tinted_glass", true),
            ("white_stained_glass", true),
            ("honey_block", true),
            ("packed_ice", false),
            ("stone", false),
        ] {
            let l = look(BlockId::parse(name).unwrap());
            assert_eq!(l.alpha < 255, clear, "{name}");
        }
        let leaves = look(BlockId::parse("oak_leaves").unwrap()).alpha;
        let glass = look(BlockId::parse("glass").unwrap()).alpha;
        let tinted = look(BlockId::parse("tinted_glass").unwrap()).alpha;
        assert!(glass < leaves && glass < tinted);
    }

    #[test]
    fn air_and_missing_sections_mesh_to_nothing() {
        let w = World::new();
        assert_eq!(mesh_section(&w, IVec3::ZERO, 0).quad_count(), 0);
        let mut w = World::new();
        w.set(IVec3::ZERO, block("stone"));
        w.set(IVec3::ZERO, BlockId::AIR);
        assert_eq!(mesh_section(&w, IVec3::ZERO, 0).quad_count(), 0);
    }

    #[test]
    fn faces_on_the_section_border_know_the_neighbour() {
        let mut w = World::new();
        w.set(IVec3::new(15, 5, 5), block("stone"));
        assert_eq!(mesh_section(&w, IVec3::ZERO, 0).opaque.len(), 6);
        w.set(IVec3::new(16, 5, 5), block("stone"));
        assert_eq!(mesh_section(&w, IVec3::ZERO, 0).opaque.len(), 5);
        let mut n = World::new();
        n.set(IVec3::new(-1, 0, 0), block("stone"));
        n.set(IVec3::new(0, 0, 0), block("stone"));
        assert_eq!(mesh_section(&n, IVec3::new(-1, 0, 0), 0).opaque.len(), 5);
    }

    #[test]
    fn lod_keeps_the_silhouette_with_fewer_cells() {
        let mut w = World::new();
        cube(&mut w, IVec3::ZERO, IVec3::splat(15), "stone");
        let m = mesh_section(&w, IVec3::ZERO, 2);
        assert_eq!(m.opaque.len(), 6);
        assert_eq!(area(&m), 6 * 256);
        // A wall two blocks thick survives the downsampling by 2.
        let mut t = World::new();
        cube(&mut t, IVec3::ZERO, IVec3::new(15, 15, 1), "stone");
        assert!(mesh_section(&t, IVec3::ZERO, 1).quad_count() > 0);
        let mut s = World::new();
        for i in 0..8 {
            s.set(IVec3::new(i * 2, i * 2, 0), block("stone"));
        }
        assert!(
            mesh_section(&s, IVec3::ZERO, 0).quad_count()
                > mesh_section(&s, IVec3::ZERO, 3).quad_count()
        );
    }

    #[test]
    fn quad_corners_follow_the_face() {
        let q = Quad {
            min: [1.0, 2.0, 3.0],
            size: [0.0, 4.0, 5.0],
            face: 0,
            rgba: [0; 4],
            layer: RenderLayer::Solid,
            ao: [3; 4],
            emission: 0,
        };
        let c = q.corners();
        assert_eq!(c[0], [1.0, 2.0, 3.0]);
        assert_eq!(c[2], [1.0, 6.0, 8.0]);
        assert_eq!(q.max(), [1.0, 6.0, 8.0]);
    }
}

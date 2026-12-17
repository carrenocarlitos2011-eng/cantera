//! Draws the meshed chunks with wgpu inside egui's render pass (an
//! `egui_wgpu` paint callback). One vertex/index buffer pair per chunk; the
//! atlas texture and the camera uniform are shared.

use super::atlas::Atlas;
use super::camera::aabb_visible;
use super::mesher::{face_axes, quad_indices, BoxQuad, Quad, AO_CURVE, FACE_DIRS, SIDE};
use bytemuck::{Pod, Zeroable};
use cantera_core::mesh::{Mesh, Texture};
use cantera_core::model::BakedQuad;
use cantera_world::{BlockId, IBox, SectionKind, World};
use eframe::egui;
use eframe::egui_wgpu::{self, wgpu, wgpu::util::DeviceExt};
use glam::{IVec3, Mat4, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// Preview face limit; chunks past it are not uploaded (export unaffected).
pub const MAX_FACES: u64 = 12_000_000;
/// No block is highlighted.
pub const NO_HIGHLIGHT: u32 = u32::MAX;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub slot: [f32; 4],
    pub shade: f32,
    pub block: u32,
    /// Packed: bits 0..8 = ao (0..255), bits 8..12 = emission (0..15),
    /// bit 12 = water, bit 13 = hidden, bit 14 = material boundary, bits 16..24 = normal_oct.x, bits 24..32 = normal_oct.y.
    pub packed: u32,
}

pub fn mark_hidden(quad: &BoxQuad, vertices: &mut [Vertex; 4]) {
    for vertex in vertices {
        vertex.packed |= (u32::from(quad.hidden) << 13) | (u32::from(quad.material_boundary) << 14);
    }
}

const _: () = assert!(std::mem::size_of::<Vertex>() == 48);

pub fn encode_oct_normal(n: [f32; 3]) -> [u8; 2] {
    let v = Vec3::from(n);
    let len = v.x.abs() + v.y.abs() + v.z.abs();
    if len <= 1e-6 {
        return [128, 128];
    }
    let mut ox = v.x / len;
    let mut oy = v.y / len;
    if v.z < 0.0 {
        let nx = (1.0 - oy.abs()) * if ox >= 0.0 { 1.0 } else { -1.0 };
        let ny = (1.0 - ox.abs()) * if oy >= 0.0 { 1.0 } else { -1.0 };
        ox = nx;
        oy = ny;
    }
    let enc = |f: f32| ((f.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8;
    [enc(ox), enc(oy)]
}

pub fn pack_vertex_data(ao: f32, emission: u8, is_water: bool, normal: [f32; 3]) -> u32 {
    let ao_u8 = (ao.clamp(0.0, 1.0) * 255.0).round() as u32;
    let em = u32::from(emission.min(15));
    let water = u32::from(is_water);
    let [ox, oy] = encode_oct_normal(normal);
    ao_u8 | (em << 8) | (water << 12) | (u32::from(ox) << 16) | (u32::from(oy) << 24)
}

/// Unit-cube corners of each face, counter-clockwise seen from outside, in
/// the global face order (+X, -X, +Y, -Y, +Z, -Z).
const CORNERS: [[[f32; 3]; 4]; 6] = [
    [[1., 0., 0.], [1., 1., 0.], [1., 1., 1.], [1., 0., 1.]],
    [[0., 0., 0.], [0., 0., 1.], [0., 1., 1.], [0., 1., 0.]],
    [[0., 1., 0.], [0., 1., 1.], [1., 1., 1.], [1., 1., 0.]],
    [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
    [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]],
    [[0., 0., 0.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]],
];
/// Light per face: top brightest, bottom darkest (like the game).
const SHADE: [f32; 6] = [0.8, 0.8, 1.0, 0.5, 0.6, 0.6];

/// Corners of the planes of a plant, counter-clockwise seen from the side
/// they face: two diagonals, each facing both ways.
const CROSS_CORNERS: [[[f32; 3]; 4]; 4] = [
    [[0., 0., 0.], [1., 0., 1.], [1., 1., 1.], [0., 1., 0.]],
    [[0., 0., 0.], [0., 1., 0.], [1., 1., 1.], [1., 0., 1.]],
    [[1., 0., 0.], [0., 0., 1.], [0., 1., 1.], [1., 1., 0.]],
    [[1., 0., 0.], [1., 1., 0.], [0., 1., 1.], [0., 0., 1.]],
];
/// Texture coordinates of the corners above: the first plane of each pair
/// runs bottom-left, bottom-right, top-right, top-left.
const CROSS_UVS: [[[f32; 2]; 4]; 4] = [
    [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
    [[0., 1.], [0., 0.], [1., 0.], [1., 1.]],
    [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
    [[0., 1.], [0., 0.], [1., 0.], [1., 1.]],
];
const CROSS_SHADE: f32 = 0.9;

/// The four vertices of a quad (draw as triangles 0-1-2 and 0-2-3).
pub fn quad_vertices(q: &BoxQuad, uv: [f32; 4]) -> [Vertex; 4] {
    quad_vertices_lit(q, uv, 0, false)
}

/// Like [`quad_vertices`], packing block light `emission` (`0..=15`) and `is_water`.
pub fn quad_vertices_lit(q: &BoxQuad, uv: [f32; 4], emission: u8, is_water: bool) -> [Vertex; 4] {
    let base = q.cell.as_vec3();
    let slot = [uv[0], uv[1], uv[2] - uv[0], uv[3] - uv[1]];
    if q.face >= 6 {
        let plane = (q.face - 6) as usize;
        let p0 = Vec3::from(CROSS_CORNERS[plane][0]);
        let p1 = Vec3::from(CROSS_CORNERS[plane][1]);
        let p2 = Vec3::from(CROSS_CORNERS[plane][2]);
        let normal: [f32; 3] = (p1 - p0).cross(p2 - p0).normalize_or_zero().into();
        let packed = pack_vertex_data(1.0, emission, is_water, normal);
        return std::array::from_fn(|i| {
            let c = CROSS_CORNERS[plane][i];
            Vertex {
                pos: [base.x + c[0], base.y + c[1], base.z + c[2]],
                uv: CROSS_UVS[plane][i],
                slot,
                shade: CROSS_SHADE,
                block: q.block,
                packed,
            }
        });
    }
    let face = q.face as usize;
    let normal = match face {
        0 => [1.0, 0.0, 0.0],
        1 => [-1.0, 0.0, 0.0],
        2 => [0.0, 1.0, 0.0],
        3 => [0.0, -1.0, 0.0],
        4 => [0.0, 0.0, 1.0],
        _ => [0.0, 0.0, -1.0],
    };
    let scale = f32::from(q.scale.max(1));
    let (lo, extent) = if q.span == [1, 1] && q.scale <= 1 {
        let lo = Vec3::from(q.min.map(f32::from)) / 16.0;
        let hi = Vec3::from(q.max.map(f32::from)) / 16.0;
        (lo, hi - lo)
    } else {
        let (_, u, v) = face_axes(q.face);
        let mut ext = [scale; 3];
        ext[u] = f32::from(q.span[0]) * scale;
        ext[v] = f32::from(q.span[1]) * scale;
        (Vec3::ZERO, Vec3::from(ext))
    };
    let y_top = if q.span == [1, 1] && q.scale <= 1 {
        1.0
    } else {
        extent.y
    };
    let mut vertices = std::array::from_fn(|i| {
        let c = CORNERS[face][i];
        let p = lo + Vec3::from(c) * extent;
        // LOD quads (scale > 1) signal the shader via negative UV to sample
        // the 1 px mip (average tile colour) instead of repeating the tile.
        let uv_out = if q.scale > 1 {
            [-1.0, -1.0]
        } else {
            // Texture coordinates in block units: sides keep the texture's top up,
            // and a box smaller than the cell shows the part of the texture it covers.
            let (s, t) = match face {
                0 | 1 => (p.z, y_top - p.y),
                4 | 5 => (p.x, y_top - p.y),
                _ => (p.x, p.z),
            };
            [s, t]
        };
        Vertex {
            pos: (base + p).into(),
            uv: uv_out,
            slot,
            shade: SHADE[face],
            block: q.block,
            packed: pack_vertex_data(AO_CURVE[q.ao[i] as usize], emission, is_water, normal),
        }
    });
    mark_hidden(q, &mut vertices);
    vertices
}

/// Largest texture coordinate of a model quad: the shader repeats tiles
/// with `fract`, so a corner at exactly 1 would wrap to the far edge.
const MAX_MODEL_UV: f32 = 1.0 - 1.0 / 1024.0;

/// The vertices of quad `q` of a block's client model placed at `cell`,
/// textured from the atlas slot `uv`.
pub fn model_vertices(cell: IVec3, block: u32, q: &BakedQuad, uv: [f32; 4]) -> [Vertex; 4] {
    model_vertices_lit(cell, block, q, uv, 0, false)
}

/// Like [`model_vertices`], packing block light `emission` (`0..=15`) and `is_water`.
pub fn model_vertices_lit(
    cell: IVec3,
    block: u32,
    q: &BakedQuad,
    uv: [f32; 4],
    emission: u8,
    is_water: bool,
) -> [Vertex; 4] {
    let base = cell.as_vec3();
    let slot = [uv[0], uv[1], uv[2] - uv[0], uv[3] - uv[1]];
    // Each axis lit like the box face it faces, blended for slanted quads.
    let [x, y, z] = q.normal;
    let shade = if q.shade {
        x * x * SHADE[0] + z * z * SHADE[4] + y * y * if y > 0.0 { SHADE[2] } else { SHADE[3] }
    } else {
        1.0
    };
    let packed = pack_vertex_data(1.0, emission, is_water, q.normal);
    let mut vertices = std::array::from_fn(|i| Vertex {
        pos: (base + Vec3::from(q.pos[i])).into(),
        uv: q.uv[i].map(|t| t.clamp(0.0, MAX_MODEL_UV)),
        slot,
        shade,
        block,
        packed,
    });
    // The preview culls back faces. Match the normal supplied by the model,
    // keeping each position and its UV together when reversing the quad.
    let [a, b, c, _] = q.pos.map(Vec3::from);
    if (b - a).cross(c - a).dot(Vec3::from(q.normal)) < 0.0 {
        vertices.swap(1, 3);
    }
    vertices
}

/// Preserve the baked face's UV rotation and orientation over greedy repeats.
pub fn cube_model_vertices(face: &BoxQuad, model: &BakedQuad, slot: [f32; 4]) -> [Vertex; 4] {
    cube_model_vertices_lit(face, model, slot, 0, false)
}

/// Like [`cube_model_vertices`], packing block light `emission` (`0..=15`) and `is_water`.
pub fn cube_model_vertices_lit(
    face: &BoxQuad,
    model: &BakedQuad,
    slot: [f32; 4],
    emission: u8,
    is_water: bool,
) -> [Vertex; 4] {
    let mut vertices = quad_vertices_lit(face, slot, emission, is_water);
    if face.scale > 1 {
        return vertices;
    }
    let origin = Vec3::from(model.pos[0]);
    let a = Vec3::from(model.pos[1]) - origin;
    let b = Vec3::from(model.pos[3]) - origin;
    for vertex in &mut vertices {
        let p = Vec3::from(vertex.pos) - face.cell.as_vec3() - origin;
        let u = p.dot(a) / a.length_squared();
        let v = p.dot(b) / b.length_squared();
        vertex.uv = std::array::from_fn(|i| {
            model.uv[0][i]
                + u * (model.uv[1][i] - model.uv[0][i])
                + v * (model.uv[3][i] - model.uv[0][i])
        });
        if !model.shade {
            vertex.shade = 1.0;
        }
    }
    // Negative U signals LOD in the shader. Integer offsets preserve repeat
    // sampling while keeping reversed, merged texture coordinates positive.
    for axis in 0..2 {
        let min = vertices
            .iter()
            .map(|v| v.uv[axis])
            .fold(f32::INFINITY, f32::min);
        let offset = (-min).max(0.0).ceil();
        for vertex in &mut vertices {
            vertex.uv[axis] += offset;
        }
    }
    vertices
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum AtmospherePreset {
    #[default]
    CanteraStudio,
    ClearNoon,
    GoldenSunset,
    NightGlow,
    ClayMaquette,
}

impl AtmospherePreset {
    pub const ALL: [Self; 5] = [
        Self::CanteraStudio,
        Self::ClearNoon,
        Self::GoldenSunset,
        Self::NightGlow,
        Self::ClayMaquette,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CanteraStudio => "Cantera Studio",
            Self::ClearNoon => "Clear Noon",
            Self::GoldenSunset => "Golden Sunset",
            Self::NightGlow => "Night Glow",
            Self::ClayMaquette => "Clay Maquette",
        }
    }

    pub fn params(self) -> AtmosphereParams {
        match self {
            Self::CanteraStudio => AtmosphereParams {
                sun_dir: Vec3::new(0.42, 0.85, 0.31).normalize().into(),
                sun_color: [0.30, 0.29, 0.27],
                sky_color: [0.85, 0.89, 0.96],
                ground_color: [0.58, 0.56, 0.54],
                ambient: 0.95,
                bloom_intensity: 0.45,
                clay_mix: 0.0,
                bg_top: [0.16, 0.18, 0.22],
                bg_bottom: [0.10, 0.11, 0.14],
            },
            Self::ClearNoon => AtmosphereParams {
                sun_dir: Vec3::new(0.28, 0.94, 0.18).normalize().into(),
                sun_color: [0.42, 0.41, 0.38],
                sky_color: [0.82, 0.92, 1.00],
                ground_color: [0.56, 0.58, 0.55],
                ambient: 0.92,
                bloom_intensity: 0.25,
                clay_mix: 0.0,
                bg_top: [0.42, 0.66, 0.92],
                bg_bottom: [0.76, 0.88, 0.98],
            },
            Self::GoldenSunset => AtmosphereParams {
                sun_dir: Vec3::new(0.82, 0.26, 0.51).normalize().into(),
                sun_color: [0.58, 0.36, 0.18],
                sky_color: [0.96, 0.64, 0.44],
                ground_color: [0.36, 0.28, 0.34],
                ambient: 0.82,
                bloom_intensity: 0.65,
                clay_mix: 0.0,
                bg_top: [0.22, 0.19, 0.34],
                bg_bottom: [0.84, 0.48, 0.30],
            },
            Self::NightGlow => AtmosphereParams {
                sun_dir: Vec3::new(-0.35, 0.78, -0.52).normalize().into(),
                sun_color: [0.09, 0.13, 0.24],
                sky_color: [0.16, 0.22, 0.38],
                ground_color: [0.08, 0.10, 0.16],
                ambient: 0.26,
                bloom_intensity: 1.25,
                clay_mix: 0.0,
                bg_top: [0.03, 0.05, 0.10],
                bg_bottom: [0.07, 0.10, 0.18],
            },
            Self::ClayMaquette => AtmosphereParams {
                sun_dir: Vec3::new(0.48, 0.79, 0.38).normalize().into(),
                sun_color: [0.34, 0.33, 0.31],
                sky_color: [0.88, 0.87, 0.85],
                ground_color: [0.52, 0.50, 0.48],
                ambient: 0.92,
                bloom_intensity: 0.0,
                clay_mix: 1.0,
                bg_top: [0.20, 0.20, 0.21],
                bg_bottom: [0.13, 0.13, 0.14],
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtmosphereParams {
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub ambient: f32,
    pub bloom_intensity: f32,
    pub clay_mix: f32,
    pub bg_top: [f32; 3],
    pub bg_bottom: [f32; 3],
}

impl Default for AtmosphereParams {
    fn default() -> Self {
        AtmospherePreset::CanteraStudio.params()
    }
}

impl AtmosphereParams {
    pub fn from_preset(preset: AtmospherePreset) -> Self {
        preset.params()
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp3 = |a: [f32; 3], b: [f32; 3]| {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        };
        let sun = Vec3::from(lerp3(self.sun_dir, other.sun_dir)).normalize_or_zero();
        Self {
            sun_dir: sun.into(),
            sun_color: lerp3(self.sun_color, other.sun_color),
            sky_color: lerp3(self.sky_color, other.sky_color),
            ground_color: lerp3(self.ground_color, other.ground_color),
            ambient: self.ambient + (other.ambient - self.ambient) * t,
            bloom_intensity: self.bloom_intensity
                + (other.bloom_intensity - self.bloom_intensity) * t,
            clay_mix: self.clay_mix + (other.clay_mix - self.clay_mix) * t,
            bg_top: lerp3(self.bg_top, other.bg_top),
            bg_bottom: lerp3(self.bg_bottom, other.bg_bottom),
        }
    }

    pub fn bg_colors(self) -> (egui::Color32, egui::Color32) {
        let to_c = |c: [f32; 3]| {
            egui::Color32::from_rgb(
                (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            )
        };
        (to_c(self.bg_top), to_c(self.bg_bottom))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sky_color: [f32; 4],
    ground_color: [f32; 4],
    highlight: u32,
    max_mip: f32,
    ao_enabled: u32,
    bloom_enabled: u32,
    overlay_opacity: f32,
    ground_y: f32,
    ghost_time: f32,
    pad_cad1: f32,
    grid_eye_radius: [f32; 4],
    grid_color: [f32; 4],
    xray_solo_block: u32,
    cut_y_min: f32,
    cut_y_max: f32,
    guide_y: f32,
    preview_cut_min: [f32; 4],
    preview_cut_max: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Comparison {
    #[default]
    Off,
    Opacity(f32),
    Split(f32),
}

fn scissor_rect(info: egui::PaintCallbackInfo) -> [u32; 4] {
    let pixels = info.clip_rect_in_pixels();
    [
        pixels.left_px,
        pixels.top_px,
        pixels.width_px,
        pixels.height_px,
    ]
    .map(|value| value as u32)
}

fn split_scissor_rects(info: egui::PaintCallbackInfo, split_x: f32) -> [Option<[u32; 4]>; 2] {
    let [x, y, width, height] = scissor_rect(egui::PaintCallbackInfo {
        clip_rect: info.viewport.intersect(info.clip_rect),
        ..info
    });
    let right = x + width;
    let divider = (egui::lerp(info.viewport.x_range(), split_x.clamp(0.0, 1.0))
        * info.pixels_per_point)
        .round()
        .clamp(x as f32, right as f32) as u32;
    [
        (divider > x && height > 0).then_some([x, y, divider - x, height]),
        (divider < right && height > 0).then_some([divider, y, right - divider, height]),
    ]
}

fn box_corners(min: Vec3, max: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|corner| {
        Vec3::from_array(std::array::from_fn(|axis| {
            if corner & (1 << axis) == 0 {
                min[axis]
            } else {
                max[axis]
            }
        }))
    })
}

fn corner_brackets(min: Vec3, max: Vec3) -> [[Vec3; 2]; 24] {
    let length = (0.25 * (max - min).min_element()).min(0.35);
    let corners = box_corners(min, max);
    std::array::from_fn(|index| {
        let (corner, axis) = (index / 3, index % 3);
        let start = corners[corner];
        let mut end = start;
        end[axis] += if corner & (1 << axis) == 0 {
            length
        } else {
            -length
        };
        [start, end]
    })
}

pub struct CadBox {
    pub bounds: IBox,
    pub color: egui::Color32,
    pub selection: bool,
}

pub struct CadGizmo {
    pub from: Option<Vec3>,
    pub center: Vec3,
    pub radius: f32,
    pub color: egui::Color32,
}

pub fn dimension_rulers(bounds: IBox) -> [[Vec3; 2]; 3] {
    let min = bounds.min.as_vec3();
    let max = bounds.max.as_vec3() + Vec3::ONE;
    let gap = ((max - min).max_element() * 0.04).clamp(0.35, 4.0);
    std::array::from_fn(|axis| {
        let mut start = min - Vec3::splat(gap);
        start[axis] = min[axis];
        let mut end = start;
        end[axis] = max[axis];
        [start, end]
    })
}

#[derive(Clone, Copy)]
pub struct PreviewTile {
    pub min: Vec3,
    pub max: Vec3,
    pub color: egui::Color32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CadVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

fn rgb(color: egui::Color32) -> [f32; 3] {
    [color.r(), color.g(), color.b()].map(|channel| f32::from(channel) / 255.0)
}

fn cad_vertices(
    points: impl IntoIterator<Item = Vec3>,
    color: [f32; 4],
) -> impl Iterator<Item = CadVertex> {
    points.into_iter().map(move |pos| CadVertex {
        pos: pos.into(),
        color,
    })
}

fn cad_geometry(
    boxes: &[CadBox],
    gizmos: &[CadGizmo],
    rulers: Option<IBox>,
    ruler_color: egui::Color32,
) -> (Vec<CadVertex>, Vec<CadVertex>, Vec<CadVertex>) {
    let (mut faces, mut edges, mut brackets) = (Vec::new(), Vec::new(), Vec::new());
    for mark in boxes {
        let min = mark.bounds.min.as_vec3();
        let max = mark.bounds.max.as_vec3() + Vec3::ONE;
        let [r, g, b] = rgb(mark.color);
        let corners = box_corners(min, max);
        for (index, &start) in corners.iter().enumerate() {
            for bit in [1, 2, 4] {
                if index & bit == 0 {
                    edges.extend(cad_vertices([start, corners[index | bit]], [r, g, b, 1.0]));
                }
            }
        }
        if mark.selection {
            for quad in CORNERS {
                faces.extend(cad_vertices(
                    [0, 1, 2, 0, 2, 3].map(|i| min + Vec3::from(quad[i]) * (max - min)),
                    [r, g, b, 0.08],
                ));
            }
            let bright = [r, g, b].map(|channel| channel + (1.0 - channel) * 0.65);
            brackets.extend(cad_vertices(
                corner_brackets(min, max).into_iter().flatten(),
                [bright[0], bright[1], bright[2], 1.0],
            ));
        }
    }
    for gizmo in gizmos {
        let [r, g, b] = rgb(gizmo.color);
        let color = [r, g, b, 1.0];
        if let Some(start) = gizmo.from {
            brackets.extend(cad_vertices([start, gizmo.center], color));
        }
        for axis in 0..3 {
            for &a in &FACE_DIRS[axis * 2..axis * 2 + 2] {
                let next = (axis + 1) % 3;
                for &b in &FACE_DIRS[next * 2..next * 2 + 2] {
                    brackets.extend(cad_vertices(
                        [
                            gizmo.center + a.as_vec3() * gizmo.radius,
                            gizmo.center + b.as_vec3() * gizmo.radius,
                        ],
                        color,
                    ));
                }
            }
        }
    }
    if let Some(bounds) = rulers {
        let [r, g, b] = rgb(ruler_color);
        brackets.extend(cad_vertices(
            dimension_rulers(bounds).into_iter().flatten(),
            [r, g, b, 0.85],
        ));
    }
    (faces, edges, brackets)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upload {
    Reuse,
    Grow(u64),
}

pub fn plan_upload(capacity: u64, needed: u64) -> Upload {
    if needed <= capacity {
        Upload::Reuse
    } else {
        Upload::Grow(needed.next_power_of_two())
    }
}

#[derive(Default)]
struct SortState {
    section: Option<IVec3>,
}

impl SortState {
    fn update(&mut self, eye: Vec3) -> bool {
        let section = (eye / SIDE as f32).floor().as_ivec3();
        let changed = self.section != Some(section);
        self.section = Some(section);
        changed
    }
}

fn sort_sections(sections: &mut [IVec3], eye: Vec3) {
    sections.sort_by(|a, b| {
        let distance = |section: &IVec3| {
            ((section.as_vec3() + Vec3::splat(0.5)) * SIDE as f32 - eye).length_squared()
        };
        distance(b)
            .total_cmp(&distance(a))
            .then_with(|| a.to_array().cmp(&b.to_array()))
    });
}

fn sorted_quad_indices(centers: &[Vec3], eye: Vec3) -> Vec<u32> {
    let mut order: Vec<usize> = (0..centers.len()).collect();
    order.sort_by(|&a, &b| {
        (centers[b] - eye)
            .length_squared()
            .total_cmp(&(centers[a] - eye).length_squared())
    });
    order
        .into_iter()
        .flat_map(|i| [0, 1, 2, 0, 2, 3].map(|k| i as u32 * 4 + k))
        .collect()
}

fn translucent_blend() -> wgpu::BlendState {
    wgpu::BlendState::ALPHA_BLENDING
}

fn translucent_shader() -> String {
    SHADER
        .replace("if (texel.a < 0.5)", "if (texel.a <= 0.0)")
        .replace("// TRANSLUCENT_HOOK", TRANSLUCENT_FRESNEL_WGSL)
        .replace("select(1.0, 0.12, ghost)", "select(texel.a, 0.12, ghost)")
}

const TRANSLUCENT_FRESNEL_WGSL: &str = r#"
    var n_surf = n;
    if (in.is_water != 0u) {
        let p = in.world_pos.xz * 2.5 + vec2<f32>(u.camera_pos.w * 1.3, u.camera_pos.w * 0.9);
        let rx = sin(p.x * 1.7 + p.y * 0.8) * 0.04;
        let rz = cos(p.y * 1.9 - p.x * 0.7) * 0.04;
        n_surf = normalize(n_surf + vec3<f32>(rx, 0.0, rz));
    }
    let view_dir = normalize(u.camera_pos.xyz - in.world_pos);
    let ndotv = max(dot(n_surf, view_dir), 0.0);
    let fresnel = 0.04 + 0.96 * pow(1.0 - ndotv, 4.0);
    let sun_d = normalize(u.sun_dir.xyz);
    let half_vec = normalize(sun_d + view_dir);
    let spec = pow(max(dot(n_surf, half_vec), 0.0), 48.0) * 0.45;
    c = mix(c, u.sky_color.rgb, fresnel * 0.55) + u.sun_color.rgb * spec;
"#;

struct ChunkBuffers {
    vertices: wgpu::Buffer,
    v_cap: u64,
    indices: wgpu::Buffer,
    i_cap: u64,
    index_count: u32,
    faces: u64,
    min: Vec3,
    max: Vec3,
    centers: Vec<Vec3>,
}

/// Triangles of the original model drawn at most (more are skipped evenly).
pub const MAX_OVERLAY_TRIANGLES: usize = 1_000_000;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct OverlayVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

/// Boundary mesh of a voxel footprint. Each shared face is omitted; edge
/// masks keep creases and drop the seams between coplanar faces.
#[derive(Default)]
pub struct BrushPreview {
    pub cells: Vec<IVec3>,
    pub vertices: Arc<[OverlayVertex]>,
    pub edges: Vec<[IVec3; 2]>,
}

impl BrushPreview {
    pub fn update(&mut self, cells: Vec<IVec3>) {
        if cells == self.cells {
            return;
        }
        let occupied: HashSet<_> = cells.iter().copied().collect();
        let mut vertices = Vec::new();
        let mut edges: HashMap<[IVec3; 2], u8> = HashMap::new();
        for &cell in &cells {
            for (face, normal) in FACE_DIRS.into_iter().enumerate() {
                if occupied.contains(&cell.saturating_add(normal)) {
                    continue;
                }
                let corners = CORNERS[face].map(|c| cell + Vec3::from(c).as_ivec3());
                for i in [0, 1, 2, 0, 2, 3] {
                    vertices.push(OverlayVertex {
                        pos: corners[i].as_vec3().into(),
                        normal: normal.as_vec3().into(),
                    });
                }
                for i in 0..4 {
                    let (a, b) = (corners[i], corners[(i + 1) % 4]);
                    let edge = [a.min(b), a.max(b)];
                    *edges.entry(edge).or_default() ^= 1 << face;
                }
            }
        }
        self.cells = cells;
        self.vertices = vertices.into();
        self.edges = edges
            .into_iter()
            .filter_map(|(edge, mask)| (mask != 0).then_some(edge))
            .collect();
    }

    pub fn paint_outline(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        view: Mat4,
        color: egui::Color32,
    ) {
        let stroke = egui::Stroke::new(1.2, color);
        for &[a, b] in &self.edges {
            let (Some(a), Some(b)) = (
                screen_pos(rect, view, a.as_vec3()),
                screen_pos(rect, view, b.as_vec3()),
            ) else {
                continue;
            };
            painter.line_segment([a, b], stroke);
        }
    }
}

pub fn ghost_blocks(world: &World) -> Vec<(IVec3, BlockId)> {
    let mut blocks = Vec::new();
    let mut section = [BlockId::AIR; 4096];
    for key in world.section_keys() {
        match world.read_section(key, &mut section) {
            SectionKind::Missing => continue,
            SectionKind::Cells => {}
            SectionKind::Uniform(block) => section.fill(block),
        }
        blocks.extend(
            section
                .iter()
                .enumerate()
                .filter(|(_, block)| !block.is_air())
                .map(|(i, &block)| (key * SIDE + super::mesher::local_of(i), block)),
        );
    }
    blocks
}

/// Mesh the preview's exposed faces, including the actual geometry of stairs,
/// slabs and other non-cube block states.
pub fn ghost_vertices(blocks: Vec<(IVec3, BlockId)>) -> Arc<[OverlayVertex]> {
    let catalog = cantera_core::catalog::active();
    let mut models = HashMap::new();
    let occupied: HashMap<_, _> = blocks.into_iter().filter(|(_, b)| !b.is_air()).collect();
    for &block in occupied.values() {
        models.entry(block).or_insert_with(|| {
            let name = block.name();
            catalog.baked().map_or_else(
                || Arc::new(cantera_core::model::fallback(&name)),
                |cache| cache.get(&name, 0),
            )
        });
    }
    let mut vertices = Vec::new();
    for (&pos, block) in &occupied {
        for quad in &models[block].quads {
            if let Some(face) = quad.cull {
                let side = face.index();
                if let Some(neighbor) = occupied.get(&pos.saturating_add(FACE_DIRS[side])) {
                    if models[neighbor].occludes[side ^ 1] {
                        continue;
                    }
                }
            }
            let [a, b, c, _] = quad.pos.map(Vec3::from);
            let indices = if (b - a).cross(c - a).dot(Vec3::from(quad.normal)) < 0.0 {
                [0, 3, 2, 0, 2, 1]
            } else {
                [0, 1, 2, 0, 2, 3]
            };
            for i in indices {
                vertices.push(OverlayVertex {
                    pos: (pos.as_vec3() + Vec3::from(quad.pos[i])).into(),
                    normal: quad.normal,
                });
            }
        }
    }
    vertices.into()
}

pub fn screen_pos(rect: egui::Rect, view: Mat4, point: Vec3) -> Option<egui::Pos2> {
    let clip = view * point.extend(1.0);
    (clip.w > 0.0).then(|| {
        let ndc = clip.truncate() / clip.w;
        egui::pos2(
            rect.min.x + (ndc.x + 1.0) * 0.5 * rect.width(),
            rect.min.y + (1.0 - ndc.y) * 0.5 * rect.height(),
        )
    })
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct ModelOverlayVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [f32; 3],
}

fn overlay_vertices(mesh: &Mesh, max: usize) -> BTreeMap<u32, Vec<ModelOverlayVertex>> {
    let step = mesh.triangles.len().div_ceil(max.max(1)).max(1);
    let mut batches = BTreeMap::<_, Vec<_>>::new();
    for (index, triangle) in mesh.triangles.iter().enumerate().step_by(step) {
        let material = mesh.tri_material.get(index).copied().unwrap_or(u32::MAX);
        let base = mesh
            .materials
            .get(material as usize)
            .map_or([0.5; 4], |m| m.base_color);
        let [a, b, c] = triangle.map(|i| mesh.positions[i as usize]);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        batches
            .entry(material)
            .or_default()
            .extend(triangle.map(|i| {
                let i = i as usize;
                let color = mesh.colors.as_ref().map_or([1.0; 4], |colors| colors[i]);
                ModelOverlayVertex {
                    pos: mesh.positions[i].into(),
                    normal: normal.into(),
                    uv: mesh.uvs.as_ref().map_or([0.0; 2], |uvs| uvs[i].into()),
                    color: std::array::from_fn(|c| color[c] * base[c]),
                }
            }));
    }
    batches
}

struct OverlayBatch {
    vertices: wgpu::Buffer,
    count: u32,
    material: wgpu::BindGroup,
}

fn overlay_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: Option<&Texture>,
) -> wgpu::TextureView {
    let limit = device.limits().max_texture_dimension_2d;
    let (mut width, mut height, mut bytes) = (1, 1, &[][..]);
    let resized;
    if let Some(source) = source {
        (width, height) = (source.width, source.height);
        bytes = bytemuck::cast_slice(&source.rgba);
        if width.max(height) > limit {
            let scale = f64::from(limit) / f64::from(width.max(height));
            let image = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width, height, bytes)
                .expect("loaded texture has valid dimensions");
            width = ((f64::from(width) * scale) as u32).max(1);
            height = ((f64::from(height) * scale) as u32).max(1);
            resized = image::imageops::resize(
                &image,
                width,
                height,
                image::imageops::FilterType::Triangle,
            );
            bytes = resized.as_raw();
        }
    }
    if bytes.is_empty() {
        (width, height, bytes) = (1, 1, &[255; 4]);
    }
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("cantera original material"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytes,
        )
        .create_view(&Default::default())
}

const OVERLAY_SHADER: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    highlight: u32,
    max_mip: f32,
    ao_enabled: u32,
    bloom_enabled: u32,
    overlay_opacity: f32,
    ground_y: f32,
    ghost_time: f32,
    pad_cad1: f32,
    eye_radius: vec4<f32>,
    grid_color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec3<f32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>,
      @location(2) uv: vec2<f32>, @location(3) color: vec3<f32>) -> VOut {
    var out: VOut;
    out.pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.normal = normal;
    out.uv = uv;
    out.color = color;
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    let light = normalize(vec3<f32>(0.4, 0.9, 0.3));
    let shade = 0.45 + 0.55 * abs(dot(in.normal, light));
    let c = clamp(in.color * textureSample(base_texture, base_sampler, in.uv).rgb * shade,
                  vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(OUTPUT, u.overlay_opacity);
}

@fragment
fn fs_depth(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
"#;

const CAD_SHADER: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    highlight: u32,
    max_mip: f32,
    ao_enabled: u32,
    bloom_enabled: u32,
    overlay_opacity: f32,
    ground_y: f32,
    ghost_time: f32,
    pad_cad1: f32,
    eye_radius: vec4<f32>,
    grid_color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct CadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_cad(@location(0) world: vec3<f32>, @location(1) color: vec4<f32>) -> CadOut {
    return CadOut(u.view_proj * vec4<f32>(world, 1.0), color);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_cad(in: CadOut) -> @location(0) vec4<f32> {
    let c = in.color.rgb;
    return vec4<f32>(OUTPUT, in.color.a);
}

@fragment
fn fs_hidden(in: CadOut) -> @location(0) vec4<f32> {
    if fract((in.pos.x + in.pos.y) / 12.0) >= 0.5 {
        discard;
    }
    let c = in.color.rgb;
    return vec4<f32>(OUTPUT, 0.25);
}

struct GridOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_grid(@builtin(vertex_index) index: u32) -> GridOut {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    let xz = u.eye_radius.xz + corner * u.eye_radius.w;
    let world = vec3<f32>(xz.x, u.ground_y, xz.y);
    return GridOut(u.view_proj * vec4<f32>(world, 1.0), world);
}

fn grid_lines(xz: vec2<f32>, footprint: vec2<f32>, period: f32, width: f32) -> f32 {
    let distance_to_line = abs(fract(xz / period + 0.5) - 0.5) * period;
    let pixel_distance = distance_to_line / max(footprint, vec2<f32>(0.0001));
    let coverage = 1.0 - smoothstep(vec2<f32>(width - 0.5), vec2<f32>(width + 0.5), pixel_distance);
    let resolved = 1.0 - smoothstep(vec2<f32>(period * 0.25), vec2<f32>(period * 0.75), footprint);
    let lines = coverage * resolved;
    return max(lines.x, lines.y);
}

@fragment
fn fs_grid(in: GridOut) -> @location(0) vec4<f32> {
    let xz = in.world.xz;
    let footprint = fwidth(xz);
    let minor = grid_lines(xz, footprint, 1.0, 0.55);
    let chunk = grid_lines(xz, footprint, 16.0, 0.95);
    let radius = u.eye_radius.w;
    let fade = 1.0 - smoothstep(radius * 0.16, radius, distance(in.world, u.eye_radius.xyz));
    let c = u.grid_color.rgb;
    return vec4<f32>(OUTPUT, max(minor * 0.25, chunk * 0.54) * fade);
}
"#;

struct CadPipelines {
    faces: wgpu::RenderPipeline,
    preview: wgpu::RenderPipeline,
    visible: wgpu::RenderPipeline,
    hidden: wgpu::RenderPipeline,
    grid: wgpu::RenderPipeline,
}

impl CadPipelines {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
        output: &str,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera CAD"),
            source: wgpu::ShaderSource::Wgsl(CAD_SHADER.replace("OUTPUT", output).into()),
        });
        let vertices = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CadVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
        })];
        let pipeline = |label, topology, depth, fs, cull_mode, write_depth| {
            let grid = topology == wgpu::PrimitiveTopology::TriangleStrip;
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(if grid { "vs_grid" } else { "vs_cad" }),
                    compilation_options: Default::default(),
                    buffers: if grid { &[] } else { &vertices },
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(write_depth),
                    depth_compare: Some(depth),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::{CompareFunction::*, PrimitiveTopology::*};
        Self {
            faces: pipeline(
                "cantera selection veil",
                TriangleList,
                LessEqual,
                "fs_cad",
                Some(wgpu::Face::Back),
                false,
            ),
            preview: pipeline(
                "cantera terrain preview",
                TriangleList,
                LessEqual,
                "fs_cad",
                Some(wgpu::Face::Back),
                true,
            ),
            visible: pipeline(
                "cantera visible edges",
                LineList,
                LessEqual,
                "fs_cad",
                None,
                false,
            ),
            hidden: pipeline(
                "cantera hidden edges",
                LineList,
                Greater,
                "fs_hidden",
                None,
                false,
            ),
            grid: pipeline(
                "cantera ground grid",
                TriangleStrip,
                Less,
                "fs_grid",
                None,
                false,
            ),
        }
    }
}

const BRUSH_SHADER: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    highlight: u32,
    max_mip: f32,
    ao_enabled: u32,
    bloom_enabled: u32,
    overlay_opacity: f32,
    ground_y: f32,
    ghost_time: f32,
    pad_cad1: f32,
    eye_radius: vec4<f32>,
    grid_color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>) -> VOut {
    var out: VOut;
    out.pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.pos.z -= 0.00002 * out.pos.w;
    out.normal = normal;
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(in: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if !front {
        discard;
    }
    let light = normalize(vec3<f32>(0.4, 0.9, 0.3));
    let shade = 0.45 + 0.55 * abs(dot(normalize(in.normal), light));
    let c = vec3<f32>(1.0, 0.65, 0.28) * shade;
    return vec4<f32>(OUTPUT, 0.38);
}

@fragment
fn fs_ghost(in: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if !front {
        discard;
    }
    let light = normalize(vec3<f32>(0.4, 0.9, 0.3));
    let shade = 0.62 + 0.38 * abs(dot(normalize(in.normal), light));
    let c = vec3<f32>(0.36, 0.83, 1.0) * shade;
    return vec4<f32>(OUTPUT, 0.50 + 0.035 * sin(u.ghost_time * 2.5));
}
"#;

const SHADER: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    highlight: u32,
    max_mip: f32,
    ao_enabled: u32,
    bloom_enabled: u32,
    overlay_opacity: f32,
    ground_y: f32,
    pad_cad0: f32,
    pad_cad1: f32,
    eye_radius: vec4<f32>,
    grid_color: vec4<f32>,
    xray_solo_block: u32,
    cut_y_min: f32,
    cut_y_max: f32,
    guide_y: f32,
    preview_cut_min: vec4<f32>,
    preview_cut_max: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) slot: vec4<f32>,
    @location(2) shade: f32,
    @location(3) @interpolate(flat) block: u32,
    @location(4) ao: f32,
    @location(5) emission: f32,
    @location(6) @interpolate(flat) is_water: u32,
    @location(7) normal: vec3<f32>,
    @location(8) world_pos: vec3<f32>,
    @location(9) @interpolate(flat) face_flags: u32,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>,
      @location(2) slot: vec4<f32>, @location(3) shade: f32,
      @location(4) block: u32, @location(5) packed: u32) -> VOut {
    var out: VOut;
    out.pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.uv = uv;
    out.slot = slot;
    out.shade = shade;
    out.block = block;
    out.ao = f32(packed & 255u) / 255.0;
    out.emission = f32((packed >> 8u) & 15u) / 15.0;
    out.is_water = (packed >> 12u) & 1u;
    out.face_flags = (packed >> 13u) & 3u;
    if ((out.face_flags & 1u) != 0u && u.xray_solo_block == 0xffffffffu
        && u.cut_y_min < -1e20 && u.cut_y_max > 1e20) {
        out.pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    let ox = (f32((packed >> 16u) & 255u) / 255.0) * 2.0 - 1.0;
    let oy = (f32((packed >> 24u) & 255u) / 255.0) * 2.0 - 1.0;
    var n = vec3<f32>(ox, oy, 1.0 - abs(ox) - abs(oy));
    if (n.z < 0.0) {
        let sx = select(-1.0, 1.0, n.x >= 0.0);
        let sy = select(-1.0, 1.0, n.y >= 0.0);
        n = vec3<f32>((1.0 - abs(n.y)) * sx, (1.0 - abs(n.x)) * sy, n.z);
    }
    out.normal = normalize(n);
    out.world_pos = pos;
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn visible_layer(world_pos: vec3<f32>, normal: vec3<f32>, face_flags: u32, block: u32, ghost: bool) -> f32 {
    let block_side = world_pos - normal * 0.001;
    if (u.preview_cut_min.w != 0.0 && all(block_side >= u.preview_cut_min.xyz)
        && all(block_side < u.preview_cut_max.xyz)) {
        discard;
    }
    let y = world_pos.y;
    let normal_y = normal.y;
    let owner_y = y - select(0.0, sign(normal_y) * 0.001, abs(normal_y) > 0.99);
    if (owner_y < u.cut_y_min || owner_y >= u.cut_y_max) {
        discard;
    }
    let solo = u.xray_solo_block != 0xffffffffu;
    if (ghost != (solo && block != u.xray_solo_block)) {
        discard;
    }
    if ((face_flags & 1u) != 0u) {
        let at_cut = (normal_y > 0.99 && abs(y - u.cut_y_max) < 0.01)
                  || (normal_y < -0.99 && abs(y - u.cut_y_min) < 0.01);
        let exposed_by_solo = solo && !ghost && (face_flags & 2u) != 0u;
        if (!at_cut && !exposed_by_solo) {
            discard;
        }
    }
    return owner_y;
}

fn shade(in: VOut, ghost: bool) -> vec4<f32> {
    let ddx = dpdx(in.uv) * in.slot.zw;
    let ddy = dpdy(in.uv) * in.slot.zw;
    let n = normalize(in.normal);
    let owner_y = visible_layer(in.world_pos, n, in.face_flags, in.block, ghost);
    var texel: vec4<f32>;
    if (in.uv.x < 0.0) {
        let center = in.slot.xy + 0.5 * in.slot.zw;
        texel = textureSampleLevel(atlas, atlas_sampler, center, u.max_mip);
    } else {
        let local = fract(in.uv);
        let tex = in.slot.xy + local * in.slot.zw;
        texel = textureSampleGrad(atlas, atlas_sampler, tex, ddx, ddy);
    }
    // Plants and leaves have holes: cut them out.
    if (texel.a < 0.5) {
        discard;
    }
    let clay_albedo = vec3<f32>(0.910, 0.886, 0.843);
    let base_rgb = mix(texel.rgb, clay_albedo, u.sun_color.w);
    let ao = select(1.0, in.ao, u.ao_enabled != 0u);
    let hemi = mix(u.ground_color.rgb, u.sky_color.rgb, n.y * 0.5 + 0.5);
    let ndotl = max(dot(n, normalize(u.sun_dir.xyz)), 0.0);
    let env_light = hemi * u.sky_color.w + u.sun_color.rgb * ndotl;
    let effective_shade = mix(vec3<f32>(in.shade * ao) * env_light, vec3<f32>(1.0), in.emission);
    var c = base_rgb * effective_shade;
    // TRANSLUCENT_HOOK
    if (u.guide_y > -1e20) {
        c = base_rgb;
    }
    if (in.block == u.highlight) {
        c = mix(c, vec3<f32>(0.851, 0.467, 0.259), 0.5);
    }
    c *= select(1.0, 0.45, owner_y < u.guide_y);
    return vec4<f32>(OUTPUT, select(1.0, 0.12, ghost));
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    return shade(in, false);
}

@fragment
fn fs_ghost(in: VOut) -> @location(0) vec4<f32> {
    return shade(in, true);
}
"#;

const BLOOM_EXTRACT_SHADER: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    highlight: u32,
    max_mip: f32,
    ao_enabled: u32,
    bloom_enabled: u32,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) slot: vec4<f32>,
    @location(2) emission: f32,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>,
      @location(2) slot: vec4<f32>, @location(3) _shade: f32,
      @location(4) _block: u32, @location(5) packed: u32) -> VOut {
    var out: VOut;
    out.pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.uv = uv;
    out.slot = slot;
    out.emission = f32((packed >> 8u) & 15u) / 15.0;
    return out;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    var texel: vec4<f32>;
    if (in.uv.x < 0.0) {
        let center = in.slot.xy + 0.5 * in.slot.zw;
        texel = textureSampleLevel(atlas, atlas_sampler, center, u.max_mip);
    } else {
        let local = fract(in.uv);
        let tex = in.slot.xy + local * in.slot.zw;
        texel = textureSampleLevel(atlas, atlas_sampler, tex, 0.0);
    }
    if (texel.a < 0.5) {
        discard;
    }
    if (in.emission <= 0.4) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let clay_albedo = vec3<f32>(0.910, 0.886, 0.843);
    let base_rgb = mix(texel.rgb, clay_albedo, u.sun_color.w);
    return vec4<f32>(base_rgb * in.emission, 1.0);
}
"#;

const BLOOM_BLUR_SHADER: &str = r#"
@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vid: u32) -> VOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(3.0, 1.0)
    );
    var out: VOut;
    let p = pos[vid];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn blur_5tap(uv: vec2<f32>, dir: vec2<f32>) -> vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let step_uv = dir / max(dims, vec2<f32>(1.0));
    var sum = textureSample(src_tex, src_sampler, uv) * 0.38774;
    sum += textureSample(src_tex, src_sampler, uv + step_uv) * 0.24477;
    sum += textureSample(src_tex, src_sampler, uv - step_uv) * 0.24477;
    sum += textureSample(src_tex, src_sampler, uv + step_uv * 2.0) * 0.06136;
    sum += textureSample(src_tex, src_sampler, uv - step_uv * 2.0) * 0.06136;
    return sum;
}

@fragment
fn fs_h(in: VOut) -> @location(0) vec4<f32> {
    return blur_5tap(in.uv, vec2<f32>(1.5, 0.0));
}

@fragment
fn fs_v(in: VOut) -> @location(0) vec4<f32> {
    return blur_5tap(in.uv, vec2<f32>(0.0, 1.5));
}
"#;

const BLOOM_COMPOSITE_SHADER: &str = r#"
struct Uniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    highlight: u32,
    max_mip: f32,
    ao_enabled: u32,
    bloom_enabled: u32,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var bloom_tex: texture_2d<f32>;
@group(1) @binding(1) var bloom_sampler: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vid: u32) -> VOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(3.0, 1.0)
    );
    var out: VOut;
    let p = pos[vid];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(bloom_tex, bloom_sampler, in.uv).rgb * u.sun_dir.w;
    return vec4<f32>(OUTPUT, 0.0);
}
"#;

struct BloomTargets {
    width: u32,
    height: u32,
    view_a: wgpu::TextureView,
    view_b: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    group_a: wgpu::BindGroup,
    group_b: wgpu::BindGroup,
}

/// GPU state of the preview, kept in egui-wgpu's callback resources.
pub struct SceneResources {
    pipeline: wgpu::RenderPipeline,
    translucent_pipeline: wgpu::RenderPipeline,
    bloom_extract_pipeline: wgpu::RenderPipeline,
    bloom_blur_h_pipeline: wgpu::RenderPipeline,
    bloom_blur_v_pipeline: wgpu::RenderPipeline,
    bloom_composite_pipeline: wgpu::RenderPipeline,
    bloom_sampler: wgpu::Sampler,
    bloom_targets: Option<BloomTargets>,
    sort_state: SortState,
    translucent_order: Vec<IVec3>,
    translucent_dirty: HashSet<IVec3>,
    overlay_pipeline: wgpu::RenderPipeline,
    overlay_depth: wgpu::RenderPipeline,
    overlay: Vec<OverlayBatch>,
    cad: CadPipelines,
    cad_buffer: Option<wgpu::Buffer>,
    preview_tiles: Arc<[PreviewTile]>,
    preview_buffer: Option<(wgpu::Buffer, u32)>,
    cad_ranges: [Range<u32>; 3],
    xray_pipeline: wgpu::RenderPipeline,
    xray_translucent_pipeline: wgpu::RenderPipeline,
    brush_pipeline: wgpu::RenderPipeline,
    brush_mesh: Arc<[OverlayVertex]>,
    brush_buffer: Option<wgpu::Buffer>,
    ghost_pipeline: wgpu::RenderPipeline,
    ghost_mesh: Arc<[OverlayVertex]>,
    preview_ghost: Option<wgpu::Buffer>,
    uniforms: wgpu::Buffer,
    uniform_group: wgpu::BindGroup,
    atlas_layout: wgpu::BindGroupLayout,
    atlas_group: Option<wgpu::BindGroup>,
    max_mip: f32,
    chunks: HashMap<(IVec3, bool), ChunkBuffers>,
    faces: u64,
}

impl SceneResources {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        Self::new_with_device(&rs.device, rs.target_format)
    }

    pub fn new_with_device(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        // The atlas holds sRGB bytes sampled as plain unorm, so shading
        // happens on gamma-encoded values; convert only for sRGB targets.
        let output = if target_format.is_srgb() {
            "to_linear(c)"
        } else {
            "c"
        };
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera scene"),
            source: wgpu::ShaderSource::Wgsl(SHADER.replace("OUTPUT", output).into()),
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cantera uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cantera atlas"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cantera scene"),
            bind_group_layouts: &[Some(&uniform_layout), Some(&atlas_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cantera scene"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                        2 => Float32x4,
                        3 => Float32,
                        4 => Uint32,
                        5 => Uint32
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(target_format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let translucent_shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera translucent"),
            source: wgpu::ShaderSource::Wgsl(translucent_shader().replace("OUTPUT", output).into()),
        });
        let blended = |module, entry, cull_mode| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cantera translucent"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3,
                            1 => Float32x2,
                            2 => Float32x4,
                            3 => Float32,
                            4 => Uint32,
                            5 => Uint32
                        ],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(translucent_blend()),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let translucent_pipeline = blended(&translucent_shader_module, "fs", None);
        let xray_pipeline = blended(&shader, "fs_ghost", Some(wgpu::Face::Back));
        let xray_translucent_pipeline = blended(&translucent_shader_module, "fs_ghost", None);
        let cad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cantera CAD"),
            bind_group_layouts: &[Some(&uniform_layout)],
            immediate_size: 0,
        });
        let cad = CadPipelines::new(device, &cad_layout, target_format, output);
        let overlay_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera overlay"),
            source: wgpu::ShaderSource::Wgsl(OVERLAY_SHADER.replace("OUTPUT", output).into()),
        });
        let overlay_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cantera overlay"),
            bind_group_layouts: &[Some(&uniform_layout), Some(&atlas_layout)],
            immediate_size: 0,
        });
        let overlay_vertices_layout = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ModelOverlayVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x3],
        })];
        let overlay_targets = [Some(wgpu::ColorTargetState {
            format: target_format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let overlay_depth_targets = [Some(wgpu::ColorTargetState {
            write_mask: wgpu::ColorWrites::empty(),
            ..overlay_targets[0].clone().unwrap()
        })];
        let overlay_descriptor = wgpu::RenderPipelineDescriptor {
            label: Some("cantera overlay"),
            layout: Some(&overlay_layout),
            vertex: wgpu::VertexState {
                module: &overlay_shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &overlay_vertices_layout,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Equal),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &overlay_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &overlay_targets,
            }),
            multiview_mask: None,
            cache: None,
        };
        let overlay_pipeline = device.create_render_pipeline(&overlay_descriptor);
        let overlay_depth = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cantera overlay depth"),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            fragment: Some(wgpu::FragmentState {
                module: &overlay_shader,
                entry_point: Some("fs_depth"),
                compilation_options: Default::default(),
                targets: &overlay_depth_targets,
            }),
            ..overlay_descriptor
        });
        let brush_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera brush"),
            source: wgpu::ShaderSource::Wgsl(BRUSH_SHADER.replace("OUTPUT", output).into()),
        });
        let preview_pipeline = |label, fragment| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&cad_layout),
                vertex: wgpu::VertexState {
                    module: &brush_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<OverlayVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &brush_shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &overlay_targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let brush_pipeline = preview_pipeline("cantera brush", "fs");
        let ghost_pipeline = preview_pipeline("cantera preview ghost", "fs_ghost");
        let bloom_extract_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera bloom extract"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_EXTRACT_SHADER.into()),
        });
        let bloom_extract_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cantera bloom extract"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &bloom_extract_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3,
                            1 => Float32x2,
                            2 => Float32x4,
                            3 => Float32,
                            4 => Uint32,
                            5 => Uint32
                        ],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &bloom_extract_shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });
        let bloom_blur_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera bloom blur"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_BLUR_SHADER.into()),
        });
        let bloom_blur_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cantera bloom blur"),
            bind_group_layouts: &[Some(&atlas_layout)],
            immediate_size: 0,
        });
        let make_blur = |label: &'static str, fs: &'static str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&bloom_blur_layout),
                vertex: wgpu::VertexState {
                    module: &bloom_blur_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &bloom_blur_shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let bloom_blur_h_pipeline = make_blur("cantera bloom blur h", "fs_h");
        let bloom_blur_v_pipeline = make_blur("cantera bloom blur v", "fs_v");
        let bloom_comp_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cantera bloom composite"),
            source: wgpu::ShaderSource::Wgsl(
                BLOOM_COMPOSITE_SHADER.replace("OUTPUT", output).into(),
            ),
        });
        let bloom_composite_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cantera bloom composite"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &bloom_comp_shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &bloom_comp_shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::Zero,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });
        let bloom_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cantera bloom"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cantera uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cantera uniforms"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        SceneResources {
            pipeline,
            translucent_pipeline,
            bloom_extract_pipeline,
            bloom_blur_h_pipeline,
            bloom_blur_v_pipeline,
            bloom_composite_pipeline,
            bloom_sampler,
            bloom_targets: None,
            sort_state: SortState::default(),
            translucent_order: Vec::new(),
            translucent_dirty: HashSet::new(),
            overlay_pipeline,
            overlay_depth,
            overlay: Vec::new(),
            cad,
            cad_buffer: None,
            preview_tiles: Arc::default(),
            preview_buffer: None,
            cad_ranges: [0..0, 0..0, 0..0],
            xray_pipeline,
            xray_translucent_pipeline,
            brush_pipeline,
            brush_mesh: Arc::default(),
            brush_buffer: None,
            ghost_pipeline,
            ghost_mesh: Arc::default(),
            preview_ghost: None,
            uniforms,
            uniform_group,
            atlas_layout,
            atlas_group: None,
            max_mip: 0.0,
            chunks: HashMap::new(),
            faces: 0,
        }
    }

    fn ensure_bloom_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if self
            .bloom_targets
            .as_ref()
            .is_some_and(|t| t.width == width && t.height == height)
        {
            return;
        }
        let make_tex = |label: &'static str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let view_a = make_tex("cantera bloom a").create_view(&Default::default());
        let view_b = make_tex("cantera bloom b").create_view(&Default::default());
        let depth_view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("cantera bloom depth"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth24Plus,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let make_group = |label: &'static str, view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.atlas_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom_sampler),
                    },
                ],
            })
        };
        let group_a = make_group("cantera bloom a", &view_a);
        let group_b = make_group("cantera bloom b", &view_b);
        self.bloom_targets = Some(BloomTargets {
            width,
            height,
            view_a,
            view_b,
            depth_view,
            group_a,
            group_b,
        });
    }

    pub fn set_atlas(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, atlas: &Atlas) {
        let size = wgpu::Extent3d {
            width: atlas.side,
            height: atlas.side,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cantera atlas"),
            size,
            mip_level_count: atlas.levels(),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, rgba) in std::iter::once(&atlas.rgba).chain(&atlas.mips).enumerate() {
            let side = atlas.side >> level;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = texture.create_view(&Default::default());
        // Sharp pixels up close, blended mip levels far away.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cantera atlas"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        self.max_mip = atlas.levels().saturating_sub(1) as f32;
        self.atlas_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cantera atlas"),
            layout: &self.atlas_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        }));
    }

    /// Replaces a chunk's mesh, reusing GPU buffers when they already have
    /// enough capacity. Returns `false` (and drops the chunk) when uploading
    /// it would pass [`MAX_FACES`].
    pub fn set_chunk(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        chunk: IVec3,
        translucent: bool,
        quads: &[Quad],
        vertices: impl Fn(&Quad) -> [Vertex; 4],
    ) -> bool {
        let key = (chunk, translucent);
        if translucent {
            self.translucent_dirty.insert(chunk);
        }
        let old_faces = self.chunks.get(&key).map_or(0, |c| c.faces);
        if quads.is_empty() {
            if let Some(old) = self.chunks.remove(&key) {
                self.faces -= old.faces;
            }
            return true;
        }
        let faces = quads.len() as u64;
        if self.faces - old_faces + faces > MAX_FACES {
            if let Some(old) = self.chunks.remove(&key) {
                self.faces -= old.faces;
            }
            return false;
        }
        let vertices: Vec<Vertex> = quads.iter().flat_map(vertices).collect();
        let centers: Vec<Vec3> = if translucent {
            vertices
                .as_chunks::<4>()
                .0
                .iter()
                .map(|quad| quad.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>() / 4.0)
                .collect()
        } else {
            Vec::new()
        };
        let indices: Vec<u32> = quads
            .iter()
            .enumerate()
            .flat_map(|(i, q)| {
                let ao = match q {
                    Quad::Box(b) => b.ao,
                    _ => [3; 4],
                };
                let base = i as u32 * 4;
                quad_indices(ao).map(|k| base + k)
            })
            .collect();
        let v_bytes = bytemuck::cast_slice::<Vertex, u8>(&vertices);
        let i_bytes = bytemuck::cast_slice::<u32, u8>(&indices);
        let index_count = indices.len() as u32;
        let min = (chunk * SIDE).as_vec3();
        let max = ((chunk + IVec3::ONE) * SIDE).as_vec3();

        if let Some(existing) = self.chunks.get_mut(&key) {
            if let Upload::Grow(cap) = plan_upload(existing.v_cap, v_bytes.len() as u64) {
                existing.vertices = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("cantera chunk vertices"),
                    size: cap,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                existing.v_cap = cap;
            }
            queue.write_buffer(&existing.vertices, 0, v_bytes);

            if let Upload::Grow(cap) = plan_upload(existing.i_cap, i_bytes.len() as u64) {
                existing.indices = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("cantera chunk indices"),
                    size: cap,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                existing.i_cap = cap;
            }
            queue.write_buffer(&existing.indices, 0, i_bytes);

            self.faces = self.faces - existing.faces + faces;
            existing.index_count = index_count;
            existing.faces = faces;
            existing.min = min;
            existing.max = max;
            existing.centers = centers;
        } else {
            let v_cap = (v_bytes.len() as u64).next_power_of_two();
            let v_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cantera chunk vertices"),
                size: v_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&v_buf, 0, v_bytes);

            let i_cap = (i_bytes.len() as u64).next_power_of_two();
            let i_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cantera chunk indices"),
                size: i_cap,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&i_buf, 0, i_bytes);

            self.chunks.insert(
                key,
                ChunkBuffers {
                    vertices: v_buf,
                    v_cap,
                    indices: i_buf,
                    i_cap,
                    index_count,
                    faces,
                    min,
                    max,
                    centers,
                },
            );
            self.faces += faces;
        }
        true
    }

    /// Sets (or, with `None`, removes) the model drawn over the blocks.
    pub fn set_overlay(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mesh: Option<&Mesh>) {
        self.overlay.clear();
        let Some(mesh) = mesh else { return };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let white = overlay_texture(device, queue, None);
        for (index, vertices) in overlay_vertices(mesh, MAX_OVERLAY_TRIANGLES) {
            let texture = mesh
                .uvs
                .as_ref()
                .and_then(|_| mesh.materials.get(index as usize))
                .and_then(|material| material.texture.as_ref())
                .map(|texture| overlay_texture(device, queue, Some(texture)));
            self.overlay.push(OverlayBatch {
                vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("cantera overlay"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                count: vertices.len() as u32,
                material: device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("cantera original material"),
                    layout: &self.atlas_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(
                                texture.as_ref().unwrap_or(&white),
                            ),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        },
                    ],
                }),
            });
        }
    }

    fn upload_cad(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &SceneCallback) {
        let (faces, edges, brackets) =
            cad_geometry(&frame.boxes, &frame.gizmos, frame.rulers, frame.grid_color);
        let edges_end = (faces.len() + edges.len()) as u32;
        self.cad_ranges = [
            0..faces.len() as u32,
            faces.len() as u32..edges_end,
            edges_end..edges_end + brackets.len() as u32,
        ];
        let vertices: Vec<_> = faces.into_iter().chain(edges).chain(brackets).collect();
        if vertices.is_empty() {
            return;
        }
        let bytes = bytemuck::cast_slice(&vertices);
        let capacity = self.cad_buffer.as_ref().map_or(0, wgpu::Buffer::size);
        if let Upload::Grow(size) = plan_upload(capacity, bytes.len() as u64) {
            self.cad_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cantera CAD vertices"),
                size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.cad_buffer {
            queue.write_buffer(buffer, 0, bytes);
        }
    }

    fn update_terrain_preview(&mut self, device: &wgpu::Device, tiles: &Arc<[PreviewTile]>) {
        if Arc::ptr_eq(&self.preview_tiles, tiles)
            || (self.preview_tiles.is_empty() && tiles.is_empty())
        {
            return;
        }
        self.preview_tiles = Arc::clone(tiles);
        self.preview_buffer = (!tiles.is_empty()).then(|| {
            let mut vertices = Vec::new();
            for tile in tiles.iter() {
                let color = rgb(tile.color);
                for (face, shade) in [(0, 0.72), (1, 0.72), (2, 1.0), (4, 0.83), (5, 0.83)] {
                    let [r, g, b] = color.map(|channel| channel * shade);
                    vertices.extend(cad_vertices(
                        [0, 1, 2, 0, 2, 3].map(|i| {
                            tile.min + Vec3::from(CORNERS[face][i]) * (tile.max - tile.min)
                        }),
                        [r, g, b, 0.85],
                    ));
                }
            }
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cantera terrain preview"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, vertices.len() as u32)
        });
    }

    fn paint_grid(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.cad.grid);
        pass.set_bind_group(0, &self.uniform_group, &[]);
        pass.draw(0..4, 0..1);
    }

    fn paint_blocks(&self, pass: &mut wgpu::RenderPass<'_>, view_proj: Mat4, xray: bool) {
        let Some(atlas) = &self.atlas_group else {
            self.paint_grid(pass);
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.uniform_group, &[]);
        pass.set_bind_group(1, atlas, &[]);
        for ((_, translucent), chunk) in &self.chunks {
            if *translucent || !aabb_visible(view_proj, chunk.min, chunk.max) {
                continue;
            }
            pass.set_vertex_buffer(0, chunk.vertices.slice(..));
            pass.set_index_buffer(chunk.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..chunk.index_count, 0, 0..1);
        }
        self.paint_grid(pass);
        if xray {
            pass.set_bind_group(0, &self.uniform_group, &[]);
            pass.set_bind_group(1, atlas, &[]);
            for (translucent, pipeline) in [
                (false, &self.xray_pipeline),
                (true, &self.xray_translucent_pipeline),
            ] {
                pass.set_pipeline(pipeline);
                for ((_, layer), chunk) in &self.chunks {
                    if *layer != translucent || !aabb_visible(view_proj, chunk.min, chunk.max) {
                        continue;
                    }
                    pass.set_vertex_buffer(0, chunk.vertices.slice(..));
                    pass.set_index_buffer(chunk.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..chunk.index_count, 0, 0..1);
                }
            }
        }
        pass.set_pipeline(&self.translucent_pipeline);
        pass.set_bind_group(0, &self.uniform_group, &[]);
        pass.set_bind_group(1, atlas, &[]);
        for key in &self.translucent_order {
            let chunk = &self.chunks[&(*key, true)];
            if !aabb_visible(view_proj, chunk.min, chunk.max) {
                continue;
            }
            pass.set_vertex_buffer(0, chunk.vertices.slice(..));
            pass.set_index_buffer(chunk.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..chunk.index_count, 0, 0..1);
        }
    }

    fn paint_original(&self, pass: &mut wgpu::RenderPass<'_>) {
        for pipeline in [&self.overlay_depth, &self.overlay_pipeline] {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.uniform_group, &[]);
            for batch in &self.overlay {
                pass.set_bind_group(1, &batch.material, &[]);
                pass.set_vertex_buffer(0, batch.vertices.slice(..));
                pass.draw(0..batch.count, 0..1);
            }
        }
    }

    fn paint_cad(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(buffer) = &self.cad_buffer else {
            return;
        };
        let [faces, edges, brackets] = &self.cad_ranges;
        pass.set_bind_group(0, &self.uniform_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        for (pipeline, range) in [
            (&self.cad.faces, faces),
            (&self.cad.hidden, edges),
            (&self.cad.visible, edges),
            (&self.cad.visible, brackets),
        ] {
            if !range.is_empty() {
                pass.set_pipeline(pipeline);
                pass.draw(range.clone(), 0..1);
            }
        }
    }

    pub fn clear_chunks(&mut self) {
        self.chunks.clear();
        self.translucent_order.clear();
        self.translucent_dirty.clear();
        self.faces = 0;
    }

    pub fn face_count(&self) -> u64 {
        self.faces
    }
}

/// Per-frame camera and highlight for the paint callback.
pub struct SceneCallback {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub highlight: u32,
    pub xray_solo_block: u32,
    pub cut_y_min: f32,
    pub cut_y_max: f32,
    pub guide_y: f32,
    pub terrain_preview: Arc<[PreviewTile]>,
    pub preview_cut: Option<IBox>,
    /// Draw the original model over the blocks (opacity or split curtain).
    pub comparison: Comparison,
    /// Apply per-vertex smooth ambient occlusion in the shader.
    pub ao_enabled: bool,
    /// Active atmosphere lighting parameters.
    pub atmosphere: AtmosphereParams,
    /// Enable quarter-res Gaussian bloom pass on emissive blocks.
    pub bloom_enabled: bool,
    /// Time in seconds for water normal ripple (0.0 when static).
    pub water_time: f32,
    /// Volumetric brush ghost mesh.
    pub brush_mesh: Arc<[OverlayVertex]>,
    pub ghost_mesh: Arc<[OverlayVertex]>,
    pub ghost_time: f32,
    pub ground_y: f32,
    pub grid_radius: f32,
    pub grid_color: egui::Color32,
    pub boxes: Vec<CadBox>,
    pub gizmos: Vec<CadGizmo>,
    pub rulers: Option<IBox>,
}

impl SceneCallback {
    fn prepare_with_size(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size_in_pixels: [u32; 2],
        encoder: &mut wgpu::CommandEncoder,
        scene: &mut SceneResources,
    ) {
        if !Arc::ptr_eq(&self.brush_mesh, &scene.brush_mesh) {
            scene.brush_buffer = (!self.brush_mesh.is_empty()).then(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("cantera brush ghost"),
                    contents: bytemuck::cast_slice(&self.brush_mesh),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            });
            scene.brush_mesh = Arc::clone(&self.brush_mesh);
        }
        if !Arc::ptr_eq(&self.ghost_mesh, &scene.ghost_mesh) {
            let bytes: &[u8] = bytemuck::cast_slice(&self.ghost_mesh);
            if !bytes.is_empty() {
                let capacity = scene.preview_ghost.as_ref().map_or(0, wgpu::Buffer::size);
                if let Upload::Grow(size) = plan_upload(capacity, bytes.len() as u64) {
                    scene.preview_ghost = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("cantera preview ghost"),
                        size,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                }
                if let Some(buffer) = &scene.preview_ghost {
                    queue.write_buffer(buffer, 0, bytes);
                }
            }
            scene.ghost_mesh = Arc::clone(&self.ghost_mesh);
        }
        let changed = scene.sort_state.update(self.eye);
        if changed || !scene.translucent_dirty.is_empty() {
            scene.translucent_order = scene
                .chunks
                .keys()
                .filter_map(|(key, translucent)| translucent.then_some(*key))
                .collect();
            sort_sections(&mut scene.translucent_order, self.eye);
            for key in &scene.translucent_order {
                if !changed && !scene.translucent_dirty.contains(key) {
                    continue;
                }
                let chunk = &scene.chunks[&(*key, true)];
                let indices = sorted_quad_indices(&chunk.centers, self.eye);
                queue.write_buffer(&chunk.indices, 0, bytemuck::cast_slice(&indices));
            }
            scene.translucent_dirty.clear();
        }
        let atm = self.atmosphere;
        let [r, g, b] = rgb(self.grid_color);
        let u = Uniforms {
            view_proj: self.view_proj.to_cols_array_2d(),
            camera_pos: [self.eye.x, self.eye.y, self.eye.z, self.water_time],
            sun_dir: [
                atm.sun_dir[0],
                atm.sun_dir[1],
                atm.sun_dir[2],
                atm.bloom_intensity,
            ],
            sun_color: [
                atm.sun_color[0],
                atm.sun_color[1],
                atm.sun_color[2],
                atm.clay_mix,
            ],
            sky_color: [
                atm.sky_color[0],
                atm.sky_color[1],
                atm.sky_color[2],
                atm.ambient,
            ],
            ground_color: [
                atm.ground_color[0],
                atm.ground_color[1],
                atm.ground_color[2],
                0.0,
            ],
            highlight: self.highlight,
            max_mip: scene.max_mip,
            ao_enabled: u32::from(self.ao_enabled),
            bloom_enabled: u32::from(self.bloom_enabled),
            overlay_opacity: match self.comparison {
                Comparison::Opacity(opacity) => opacity.clamp(0.0, 1.0),
                Comparison::Split(_) => 1.0,
                Comparison::Off => 0.0,
            },
            ground_y: self.ground_y,
            ghost_time: self.ghost_time,
            pad_cad1: 0.0,
            grid_eye_radius: self.eye.extend(self.grid_radius).to_array(),
            grid_color: [r, g, b, 1.0],
            xray_solo_block: self.xray_solo_block,
            cut_y_min: self.cut_y_min,
            cut_y_max: self.cut_y_max,
            guide_y: self.guide_y,
            preview_cut_min: self
                .preview_cut
                .map_or([0.0; 4], |b| b.min.as_vec3().extend(1.0).to_array()),
            preview_cut_max: self.preview_cut.map_or([0.0; 4], |b| {
                (b.max + IVec3::ONE).as_vec3().extend(1.0).to_array()
            }),
        };
        queue.write_buffer(&scene.uniforms, 0, bytemuck::bytes_of(&u));
        scene.upload_cad(device, queue, self);
        scene.update_terrain_preview(device, &self.terrain_preview);

        if scene.atlas_group.is_none()
            || !self.bloom_enabled
            || atm.bloom_intensity <= 0.001
            || scene.chunks.is_empty()
        {
            return;
        }
        let qw = (size_in_pixels[0] / 4).max(1);
        let qh = (size_in_pixels[1] / 4).max(1);
        scene.ensure_bloom_targets(device, qw, qh);
        let (Some(atlas), Some(targets)) = (&scene.atlas_group, &scene.bloom_targets) else {
            return;
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cantera bloom extract"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.view_a,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&scene.bloom_extract_pipeline);
            pass.set_bind_group(0, &scene.uniform_group, &[]);
            pass.set_bind_group(1, atlas, &[]);
            for ((_, translucent), chunk) in &scene.chunks {
                if *translucent || !aabb_visible(self.view_proj, chunk.min, chunk.max) {
                    continue;
                }
                pass.set_vertex_buffer(0, chunk.vertices.slice(..));
                pass.set_index_buffer(chunk.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..chunk.index_count, 0, 0..1);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cantera bloom blur h"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.view_b,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&scene.bloom_blur_h_pipeline);
            pass.set_bind_group(0, &targets.group_a, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cantera bloom blur v"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.view_a,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&scene.bloom_blur_v_pipeline);
            pass.set_bind_group(0, &targets.group_b, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn paint_scene(&self, pass: &mut wgpu::RenderPass<'_>, scene: &SceneResources) {
        scene.paint_blocks(pass, self.view_proj, self.xray_solo_block != NO_HIGHLIGHT);
        if matches!(self.comparison, Comparison::Opacity(opacity) if opacity > 0.0)
            && !scene.overlay.is_empty()
        {
            scene.paint_original(pass);
        }
        if let Some((buffer, count)) = &scene.preview_buffer {
            pass.set_pipeline(&scene.cad.preview);
            pass.set_bind_group(0, &scene.uniform_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let Some(vertices) = scene
            .preview_ghost
            .as_ref()
            .filter(|_| !scene.ghost_mesh.is_empty())
        {
            pass.set_pipeline(&scene.ghost_pipeline);
            pass.set_bind_group(0, &scene.uniform_group, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.draw(0..scene.ghost_mesh.len() as u32, 0..1);
        }
        scene.paint_cad(pass);
        if let Some(vertices) = &scene.brush_buffer {
            pass.set_pipeline(&scene.brush_pipeline);
            pass.set_bind_group(0, &scene.uniform_group, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.draw(0..scene.brush_mesh.len() as u32, 0..1);
        }
        if self.bloom_enabled && self.atmosphere.bloom_intensity > 0.001 {
            if let Some(targets) = &scene.bloom_targets {
                pass.set_pipeline(&scene.bloom_composite_pipeline);
                pass.set_bind_group(0, &scene.uniform_group, &[]);
                pass.set_bind_group(1, &targets.group_a, &[]);
                pass.draw(0..3, 0..1);
            }
        }
    }
}

impl egui_wgpu::CallbackTrait for SceneCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(scene) = resources.get_mut::<SceneResources>() {
            self.prepare_with_size(device, queue, screen.size_in_pixels, encoder, scene);
        }
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(scene) = resources.get::<SceneResources>() else {
            return;
        };
        if let Comparison::Split(split_x) = self.comparison {
            if !scene.overlay.is_empty() {
                let [original, blocks] = split_scissor_rects(info, split_x);
                if let Some([x, y, w, h]) = original {
                    pass.set_scissor_rect(x, y, w, h);
                    scene.paint_grid(pass);
                    scene.paint_original(pass);
                }
                if let Some([x, y, w, h]) = blocks {
                    pass.set_scissor_rect(x, y, w, h);
                    scene.paint_blocks(pass, self.view_proj, self.xray_solo_block != NO_HIGHLIGHT);
                    if let Some(vertices) = &scene.preview_ghost {
                        pass.set_pipeline(&scene.ghost_pipeline);
                        pass.set_bind_group(0, &scene.uniform_group, &[]);
                        pass.set_vertex_buffer(0, vertices.slice(..));
                        pass.draw(0..scene.ghost_mesh.len() as u32, 0..1);
                    }
                    scene.paint_cad(pass);
                }
                let [x, y, w, h] = scissor_rect(info);
                if w > 0 && h > 0 {
                    pass.set_scissor_rect(x, y, w, h);
                }
                return;
            }
        }
        self.paint_scene(pass, scene);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brush_preview_omits_internal_faces_and_coplanar_seams() {
        let mut preview = BrushPreview::default();
        preview.update(vec![IVec3::ZERO, IVec3::X]);
        assert_eq!(preview.vertices.len(), 10 * 6);
        assert_eq!(preview.edges.len(), 16);
        assert!(!preview.edges.iter().any(|[a, b]| a.x == 1 && b.x == 1));
    }

    #[test]
    fn translucent_sections_sorted_far_to_near() {
        let mut sections = vec![IVec3::ZERO, IVec3::new(3, 0, 0), IVec3::new(1, 0, 0)];
        sort_sections(&mut sections, Vec3::ZERO);
        assert_eq!(
            sections,
            [IVec3::new(3, 0, 0), IVec3::new(1, 0, 0), IVec3::ZERO]
        );
    }

    #[test]
    fn resort_only_on_section_change() {
        let mut state = SortState::default();
        assert!(state.update(Vec3::new(-0.1, 0.0, 0.0)));
        assert!(!state.update(Vec3::new(-15.9, 0.0, 0.0)));
        assert!(state.update(Vec3::ZERO));
        assert!(!state.update(Vec3::new(15.9, 0.0, 0.0)));
        assert!(state.update(Vec3::new(16.0, 0.0, 0.0)));
    }

    #[test]
    fn two_stained_glass_layers_compose_back_to_front() {
        let centers = [Vec3::new(0., 0., 1.), Vec3::new(0., 0., 4.)];
        let indices = sorted_quad_indices(&centers, Vec3::ZERO);
        assert_eq!(indices, [4, 5, 6, 4, 6, 7, 0, 1, 2, 0, 2, 3]);
        let layers = [[1., 0., 0., 0.5], [0., 0., 1., 0.5]];
        let pixel = compose_test_layers(&indices, &layers, [1., 1., 1.]);
        // Blue over white, then red over the result.
        assert_eq!(pixel, [0.75, 0.25, 0.5]);
    }

    #[test]
    fn camera_inside_water_sees_tinted() {
        let indices = sorted_quad_indices(&[Vec3::new(0., 0., 1.)], Vec3::ZERO);
        let pixel = compose_test_layers(&indices, &[[0., 0.25, 1., 0.25]], [1., 1., 1.]);
        assert_eq!(pixel, [0.75, 0.8125, 1.]);
        assert!(translucent_shader().contains("texel.a"));
        assert!(!translucent_shader().contains("texel.a < 0.5"));
    }

    fn compose_test_layers(indices: &[u32], layers: &[[f32; 4]], background: [f32; 3]) -> [f32; 3] {
        assert_eq!(
            translucent_blend().color.src_factor,
            wgpu::BlendFactor::SrcAlpha
        );
        assert_eq!(
            translucent_blend().color.dst_factor,
            wgpu::BlendFactor::OneMinusSrcAlpha
        );
        indices
            .as_chunks::<6>()
            .0
            .iter()
            .fold(background, |dst, quad| {
                let src = layers[(quad[0] / 4) as usize];
                std::array::from_fn(|i| src[i] * src[3] + dst[i] * (1. - src[3]))
            })
    }

    #[test]
    fn greedy_cube_uses_baked_rotated_uvs() {
        let face = BoxQuad::merged_cube_face(IVec3::ZERO, 2, 1, [2, 3], 1);
        let baked = BakedQuad {
            pos: CORNERS[2],
            uv: [[1., 0.], [0., 0.], [0., 1.], [1., 1.]],
            texture: "block/test".into(),
            tint: None,
            cull: Some(cantera_core::model::Face::Up),
            normal: [0., 1., 0.],
            layer: cantera_core::model::RenderLayer::Solid,
            shade: true,
        };
        let vertices = cube_model_vertices(&face, &baked, [0., 0., 1., 1.]);
        assert!(vertices.iter().all(|v| v.uv[0] >= 0.));
        assert_eq!((vertices[1].uv[0] - vertices[0].uv[0]).abs(), 2.);
        assert_eq!((vertices[3].uv[1] - vertices[0].uv[1]).abs(), 3.);
    }
    use crate::view::mesher::FACE_DIRS;
    #[test]
    fn model_vertices_face_outward_with_their_original_uvs() {
        let mut positions = CORNERS[2];
        positions.swap(1, 3);
        let model = BakedQuad {
            pos: positions,
            uv: [[0., 0.], [0.5, 0.], [0.5, 0.5], [0., 0.5]],
            texture: "block/test".into(),
            tint: None,
            cull: None,
            normal: [0., 1., 0.],
            layer: cantera_core::model::RenderLayer::Solid,
            shade: true,
        };
        let vertices = model_vertices(IVec3::ZERO, 0, &model, [0., 0., 1., 1.]);
        let [a, b, c, _] = vertices.map(|v| Vec3::from(v.pos));
        assert!((b - a).cross(c - a).dot(Vec3::Y) > 0.);
        for v in vertices {
            let index = positions.iter().position(|p| *p == v.pos).unwrap();
            assert_eq!(v.uv, model.uv[index]);
        }
    }

    #[test]
    fn shader_is_valid_wgsl() {
        use wgpu::naga;
        for (shader, output) in [
            SHADER.to_owned(),
            translucent_shader(),
            BLOOM_COMPOSITE_SHADER.to_owned(),
        ]
        .iter()
        .flat_map(|shader| ["c", "to_linear(c)"].map(move |output| (shader, output)))
        {
            let source = shader.replace("OUTPUT", output);
            let module = naga::front::wgsl::parse_str(&source).expect("parses");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .expect("validates");
        }
        for source in [BLOOM_EXTRACT_SHADER, BLOOM_BLUR_SHADER] {
            let module = naga::front::wgsl::parse_str(source).expect("parses");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .expect("validates");
        }
    }

    #[test]
    fn corner_brackets_generate_24_segments_clamped_to_small_boxes() {
        let min = Vec3::new(-3.0, 4.0, 2.0);
        for (size, expected) in [(Vec3::ONE, 0.25), (Vec3::new(20.0, 10.0, 30.0), 0.35)] {
            let max = min + size;
            let segments = corner_brackets(min, max);
            assert_eq!(segments.len(), 24);
            let mut used = std::collections::HashSet::new();
            for [corner, end] in segments {
                let delta = end - corner;
                let axis = (0..3).find(|&axis| delta[axis] != 0.0).unwrap();
                let mut corner_bits = 0;
                for i in 0..3 {
                    assert!(corner[i] == min[i] || corner[i] == max[i]);
                    corner_bits |= usize::from(corner[i] == max[i]) << i;
                    if i != axis {
                        assert_eq!(end[i], corner[i]);
                    }
                }
                assert!(used.insert((corner_bits, axis)));
                assert!((delta.length() - expected).abs() < 1e-5);
                let mid = (min[axis] + max[axis]) * 0.5;
                assert!((corner[axis] - mid) * (end[axis] - mid) > 0.0);
                assert!((end[axis] - mid).abs() < (corner[axis] - mid).abs());
            }
        }
    }

    #[test]
    fn split_scissor_rects_partition_viewport_without_overlap_or_zero_width() {
        let viewport = egui::Rect::from_min_max(egui::pos2(10.2, 3.3), egui::pos2(95.5, 54.9));
        for pixels_per_point in [1.0, 1.25, 1.5] {
            let mut info = egui::PaintCallbackInfo {
                viewport,
                clip_rect: viewport.expand(2.0),
                pixels_per_point,
                screen_size_px: [144, 100],
            };
            for clip_rect in [info.clip_rect, viewport.shrink(4.0)] {
                info.clip_rect = clip_rect;
                let [x, y, w, h] = scissor_rect(egui::PaintCallbackInfo {
                    clip_rect: viewport.intersect(clip_rect),
                    ..info
                });
                for split in [0.0, 0.001, 0.25, 0.5, 0.999, 1.0] {
                    let [left, right] = split_scissor_rects(info, split);
                    let divider = (egui::lerp(viewport.x_range(), split) * pixels_per_point)
                        .round()
                        .clamp(x as f32, (x + w) as f32) as u32;
                    assert_eq!(left, (divider > x).then_some([x, y, divider - x, h]));
                    assert_eq!(
                        right,
                        (divider < x + w).then_some([divider, y, x + w - divider, h])
                    );
                }
            }
        }
    }

    #[test]
    fn overlay_shader_is_valid_wgsl() {
        use wgpu::naga;
        for output in ["c", "to_linear(c)"] {
            for template in [OVERLAY_SHADER, CAD_SHADER, BRUSH_SHADER] {
                let source = template.replace("OUTPUT", output);
                let module = naga::front::wgsl::parse_str(&source).expect("parses");
                naga::valid::Validator::new(
                    naga::valid::ValidationFlags::all(),
                    naga::valid::Capabilities::empty(),
                )
                .validate(&module)
                .expect("validates");
            }
        }
    }

    #[test]
    fn overlay_vertices_are_flat_shaded_triangles() {
        let mut mesh = cantera_core::mesh::unit_cube_mesh(false);
        mesh.positions = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
        mesh.triangles = vec![[0, 1, 2]];
        mesh.uvs = Some(vec![glam::Vec2::ZERO, glam::Vec2::X, glam::Vec2::Y]);
        mesh.colors = Some(vec![[1.0, 0.5, 0.0, 1.0]; 3]);
        let batches = overlay_vertices(&mesh, 10);
        let v = &batches[&0];
        assert_eq!(v.len(), 3);
        assert!(v.iter().all(|v| v.normal == [0.0, 0.0, 1.0]));
        assert_eq!(v[1].pos, [1.0, 0.0, 0.0]);
        assert_eq!(v[1].uv, [1.0, 0.0]);
        assert_eq!(v[1].color, [0.5, 0.25, 0.0]);
        // A degenerate triangle has no normal but must not produce NaN.
        mesh.triangles = vec![[0; 3]];
        assert!(overlay_vertices(&mesh, 10)[&0]
            .iter()
            .all(|v| v.normal == [0.0; 3]));
    }

    #[test]
    fn overlay_keeps_at_most_the_limit_spread_evenly() {
        let mesh = cantera_core::mesh::unit_cube_mesh(false);
        let batches = overlay_vertices(&mesh, 4);
        let v = &batches[&0];
        assert!(v.len() / 3 <= 4);
        assert_eq!(v[0].pos, [0.0; 3], "starts with the first triangle");
        assert_eq!(
            overlay_vertices(&mesh, 0)[&0].len() / 3,
            1,
            "a zero limit still draws one"
        );
    }

    #[test]
    fn a_half_box_shows_half_the_texture() {
        // Top half of the cell: the side faces cover the upper part of the
        // texture, the top keeps its full area.
        let q = BoxQuad::boxed(IVec3::ZERO, 0, 1, ([0, 8, 0], [16, 16, 16]));
        let v = quad_vertices(&q, [0.0, 0.0, 1.0, 1.0]);
        let ts: Vec<f32> = v.iter().map(|v| v.uv[1]).collect();
        assert!(ts.iter().all(|t| *t <= 0.5 + 1e-6), "{ts:?}");
        let ys: Vec<f32> = v.iter().map(|v| v.pos[1]).collect();
        assert!(ys.iter().all(|y| *y >= 0.5 - 1e-6));
        let bottom_half = BoxQuad::boxed(IVec3::ZERO, 0, 1, ([0, 0, 0], [16, 8, 16]));
        let v = quad_vertices(&bottom_half, [0.0, 0.0, 1.0, 1.0]);
        assert!(v.iter().all(|v| v.uv[1] >= 0.5 - 1e-6));
        let top = BoxQuad::boxed(IVec3::ZERO, 2, 1, ([0, 0, 0], [16, 8, 16]));
        let v = quad_vertices(&top, [0.0, 0.0, 1.0, 1.0]);
        assert!(v.iter().all(|v| (v.pos[1] - 0.5).abs() < 1e-6));
    }

    #[test]
    fn a_box_face_points_outward_from_the_box() {
        let q = BoxQuad::boxed(IVec3::ZERO, 1, 1, ([4, 0, 4], [12, 16, 12]));
        let p: Vec<Vec3> = quad_vertices(&q, [0.0, 0.0, 1.0, 1.0])
            .iter()
            .map(|v| Vec3::from(v.pos))
            .collect();
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        assert!(n.abs_diff_eq(Vec3::NEG_X, 1e-6));
        assert!(
            p.iter().all(|c| (c.x - 0.25).abs() < 1e-6),
            "the -X face is at x = 4/16"
        );
    }

    #[test]
    fn plant_planes_are_flat_cover_the_cell_and_face_opposite_ways() {
        let planes: Vec<Vec<Vec3>> = (6..=9u8)
            .map(|face| {
                let q = BoxQuad::boxed(IVec3::ZERO, face, 1, ([0; 3], [16; 3]));
                quad_vertices(&q, [0.0, 0.0, 1.0, 1.0])
                    .iter()
                    .map(|v| Vec3::from(v.pos))
                    .collect()
            })
            .collect();
        let normal = |p: &[Vec3]| (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        for p in &planes {
            // Coplanar: the fourth corner lies in the plane of the other three.
            assert!((p[3] - p[0]).dot(normal(p)).abs() < 1e-6);
            let n2 = (p[2] - p[0]).cross(p[3] - p[0]).normalize();
            assert!(n2.abs_diff_eq(normal(p), 1e-6), "both triangles agree");
            assert!(normal(p).y.abs() < 1e-6, "planes stand upright");
        }
        assert!(normal(&planes[0]).abs_diff_eq(-normal(&planes[1]), 1e-6));
        assert!(normal(&planes[2]).abs_diff_eq(-normal(&planes[3]), 1e-6));
        // The two diagonals are perpendicular.
        assert!(normal(&planes[0]).dot(normal(&planes[2])).abs() < 1e-6);
    }

    #[test]
    fn quad_vertices_face_outward() {
        let cell = IVec3::new(3, 4, 5);
        let shades = [0.8, 0.8, 1.0, 0.5, 0.6, 0.6];
        for face in 0..6u8 {
            let q = BoxQuad::cube_face(cell, face, 9);
            let v = quad_vertices(&q, [0.0, 0.0, 1.0, 1.0]);
            let p: Vec<Vec3> = v.iter().map(|v| Vec3::from(v.pos)).collect();
            let normal = FACE_DIRS[face as usize].as_vec3();
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
            assert!(n.abs_diff_eq(normal, 1e-6), "face {face}: {n}");
            // Second triangle of the quad (0, 2, 3) faces the same way.
            let n2 = (p[2] - p[0]).cross(p[3] - p[0]).normalize();
            assert!(n2.abs_diff_eq(normal, 1e-6), "face {face}");
            let center = cell.as_vec3() + Vec3::splat(0.5);
            for corner in &p {
                assert!(
                    (*corner - center).dot(normal) - 0.5 == 0.0,
                    "on the {face} side"
                );
                assert!(
                    ((*corner - center).abs() - Vec3::splat(0.5))
                        .abs()
                        .max_element()
                        < 1e-6
                );
            }
            assert!(v
                .iter()
                .all(|v| v.shade == shades[face as usize] && v.block == 9));
            let mut uvs: Vec<[f32; 2]> = v.iter().map(|v| v.uv).collect();
            uvs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert_eq!(uvs, [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
        }
    }

    #[test]
    fn merged_quad_uv_repeats_and_keeps_slot() {
        // +Y face: d=1, u=Z(2), v=X(0); span=[3, 2] means 3 along Z, 2 along X.
        let q = BoxQuad::merged_cube_face(IVec3::new(1, 2, 3), 2, 7, [3, 2], 1);
        let v = quad_vertices(&q, [0.25, 0.5, 0.5, 0.75]);
        for vert in &v {
            assert_eq!(vert.slot, [0.25, 0.5, 0.25, 0.25]);
            assert!((vert.pos[1] - 3.0).abs() < 1e-6);
        }
        let mut uvs: Vec<[f32; 2]> = v.iter().map(|v| v.uv).collect();
        uvs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(uvs, [[0.0, 0.0], [0.0, 3.0], [2.0, 0.0], [2.0, 3.0]]);
    }

    #[test]
    fn plan_upload_reuses_or_grows_to_pow2() {
        assert_eq!(plan_upload(1024, 1000), Upload::Reuse);
        assert_eq!(plan_upload(1024, 1024), Upload::Reuse);
        assert_eq!(plan_upload(1024, 1025), Upload::Grow(2048));
        assert_eq!(plan_upload(0, 100), Upload::Grow(128));
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
        unsafe fn clone(p: *const ()) -> RawWaker {
            RawWaker::new(p, &VTABLE)
        }
        unsafe fn noop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut fut = std::pin::pin!(fut);
        loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(v) => return v,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    #[test]
    fn shaders_compile_and_render_all_five_atmospheres() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        })) else {
            eprintln!("SKIPPED: no GPU adapter here");
            return;
        };
        let (device, queue) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");

        let mut scene = SceneResources::new_with_device(&device, wgpu::TextureFormat::Rgba8Unorm);
        let atlas = Atlas::build(vec![
            (
                "blue".into(),
                cantera_core::mesh::Texture {
                    width: 1,
                    height: 1,
                    rgba: vec![[40, 80, 240, 255]],
                },
            ),
            (
                "lantern".into(),
                cantera_core::mesh::Texture {
                    width: 1,
                    height: 1,
                    rgba: vec![[255, 210, 110, 255]],
                },
            ),
        ]);
        scene.set_atlas(&device, &queue, &atlas);
        let blue_uv = atlas.uv("blue").unwrap();
        let lantern_uv = atlas.uv("lantern").unwrap();

        let quads = vec![
            Quad::Box(BoxQuad::cube_face(IVec3::new(-1, 0, 0), 4, 1)),
            Quad::Box(BoxQuad::cube_face(IVec3::new(1, 0, 0), 4, 2)),
        ];
        assert!(
            scene.set_chunk(&device, &queue, IVec3::ZERO, false, &quads, |q| {
                let b = q.as_box().unwrap();
                if b.block == 1 {
                    quad_vertices_lit(b, blue_uv, 0, false)
                } else {
                    quad_vertices_lit(b, lantern_uv, 15, false)
                }
            })
        );

        let (w, h) = (64u32, 64u32);
        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());
        let depth_view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("test depth"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth24Plus,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());

        let eye = Vec3::new(0.5, 0.5, 6.0);
        let view = Mat4::look_at_rh(eye, Vec3::new(0.5, 0.5, 0.5), Vec3::Y);
        let proj = Mat4::perspective_rh(45f32.to_radians(), 1.0, 0.1, 50.0);
        let view_proj = proj * view;

        let render_preset =
            |scene: &mut SceneResources, preset: AtmospherePreset, ghost_mesh| -> Vec<u8> {
                let cb = SceneCallback {
                    view_proj,
                    eye,
                    highlight: NO_HIGHLIGHT,
                    xray_solo_block: NO_HIGHLIGHT,
                    cut_y_min: f32::NEG_INFINITY,
                    cut_y_max: f32::INFINITY,
                    guide_y: f32::NEG_INFINITY,
                    terrain_preview: Arc::default(),
                    preview_cut: None,
                    ao_enabled: true,
                    atmosphere: preset.params(),
                    bloom_enabled: true,
                    water_time: 0.0,
                    brush_mesh: Arc::default(),
                    ghost_mesh,
                    ghost_time: 0.0,
                    gizmos: Vec::new(),
                    ground_y: 0.0,
                    grid_radius: 100.0,
                    grid_color: egui::Color32::GRAY,
                    boxes: Vec::new(),
                    rulers: None,
                    comparison: Comparison::Off,
                };
                let mut encoder = device.create_command_encoder(&Default::default());
                cb.prepare_with_size(&device, &queue, [w, h], &mut encoder, scene);
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("test main"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &color_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &depth_view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    cb.paint_scene(&mut pass, scene);
                }
                let bpr = w * 4;
                let readback = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("test readback"),
                    size: u64::from(bpr * h),
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                encoder.copy_texture_to_buffer(
                    color_tex.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &readback,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(bpr),
                            rows_per_image: Some(h),
                        },
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
                queue.submit([encoder.finish()]);
                let slice = readback.slice(..);
                slice.map_async(wgpu::MapMode::Read, |_| {});
                let _ = device.poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: None,
                });
                slice.get_mapped_range().expect("mapped").to_vec()
            };

        let mut night_pixels = Vec::new();
        let mut clay_pixels = Vec::new();
        for preset in AtmospherePreset::ALL {
            let pixels = render_preset(&mut scene, preset, Arc::default());
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            if preset == AtmospherePreset::NightGlow {
                night_pixels = pixels;
            } else if preset == AtmospherePreset::ClayMaquette {
                clay_pixels = pixels;
            }
        }

        let max_luma = |pixels: &[u8], x_range: std::ops::Range<u32>| -> f32 {
            let mut best = 0.0f32;
            for y in 0..h {
                for x in x_range.clone() {
                    let i = ((y * w + x) * 4) as usize;
                    let l = 0.2126 * f32::from(pixels[i])
                        + 0.7152 * f32::from(pixels[i + 1])
                        + 0.0722 * f32::from(pixels[i + 2]);
                    best = best.max(l);
                }
            }
            best
        };
        let left_luma = max_luma(&night_pixels, 0..w / 2);
        let right_luma = max_luma(&night_pixels, w / 2..w);
        assert!(
            right_luma > left_luma,
            "NightGlow lantern ({right_luma}) must be brighter than stone ({left_luma})"
        );

        // In ClayMaquette, the blue-textured left cube must be overridden to warm clay (R >= B).
        let mut clay_left_samples = 0;
        for y in 0..h {
            for x in 0..w / 2 {
                let i = ((y * w + x) * 4) as usize;
                if clay_pixels[i] > 10 || clay_pixels[i + 1] > 10 || clay_pixels[i + 2] > 10 {
                    clay_left_samples += 1;
                    assert!(
                        clay_pixels[i] >= clay_pixels[i + 2],
                        "ClayMaquette must override blue texture with warm clay: {:?}",
                        &clay_pixels[i..i + 4]
                    );
                }
            }
        }
        assert!(
            clay_left_samples > 0,
            "expected rendered pixels on left cube"
        );

        let ghost = ghost_vertices(vec![(
            IVec3::new(0, 0, 2),
            BlockId::parse("stone").unwrap(),
        )]);
        assert_eq!(ghost.len(), 36);
        let with_ghost = render_preset(
            &mut scene,
            AtmospherePreset::ClayMaquette,
            Arc::clone(&ghost),
        );
        assert_ne!(clay_pixels, with_ghost);
        let with_same_ghost = render_preset(&mut scene, AtmospherePreset::ClayMaquette, ghost);
        assert_eq!(with_ghost, with_same_ghost);
        assert_eq!(
            clay_pixels,
            render_preset(&mut scene, AtmospherePreset::ClayMaquette, Arc::default())
        );
    }
}

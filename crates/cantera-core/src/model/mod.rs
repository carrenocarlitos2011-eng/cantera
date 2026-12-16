//! Model JSON parsing and resolution.
// These internal building blocks are consumed by the subsequent baking task.
#![allow(dead_code)]
mod bake;
mod cache;
pub mod fluid;
mod json;
pub use fluid::{fluid_of, mesh_fluid, Fluid};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenderLayer {
    Solid,
    Cutout,
    Translucent,
}
mod resolve;

use std::sync::Arc;

pub use cache::{fallback, BakedCache};

/// Full-cube classification from the active baked catalog, with legacy shape fallback.
pub fn is_full_cube(state: &str) -> bool {
    crate::catalog::active().baked().map_or_else(
        || crate::shape::shape_of(state) == crate::shape::Shape::Cube,
        |cache| cache.get(state, 0).full_cube,
    )
}

/// A textured face in block coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct BakedQuad {
    pub pos: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub texture: Arc<str>,
    pub tint: Option<u8>,
    pub cull: Option<Face>,
    pub normal: [f32; 3],
    pub shade: bool,
    pub layer: RenderLayer,
}

/// The geometry and neighbor-occlusion information for a block state.
#[derive(Debug, Clone, PartialEq)]
pub struct BakedModel {
    pub quads: Vec<BakedQuad>,
    /// Transformed model cuboids: origin and three edge vectors, in block coordinates.
    pub boxes: Vec<[[f32; 3]; 4]>,
    pub occludes: [bool; 6],
    pub full_cube: bool,
    pub translucent_hint: bool,
}

/// Direction of a block face, in +X, -X, +Y, -Y, +Z, -Z order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    East,
    West,
    Up,
    Down,
    South,
    North,
}
impl Face {
    /// Index in face-direction order.
    pub const fn index(self) -> usize {
        self as usize
    }
}

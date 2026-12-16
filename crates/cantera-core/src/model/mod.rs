//! Model JSON parsing and resolution.
// These internal building blocks are consumed by the subsequent baking task.
#![allow(dead_code)]
mod bake;
mod json;
mod resolve;

use std::sync::Arc;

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
}

/// The geometry and neighbor-occlusion information for a block state.
#[derive(Debug, Clone, PartialEq)]
pub struct BakedModel {
    pub quads: Vec<BakedQuad>,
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

//! Model JSON parsing and resolution.
// These internal building blocks are consumed by the subsequent baking task.
#![allow(dead_code)]
mod json;
mod resolve;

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

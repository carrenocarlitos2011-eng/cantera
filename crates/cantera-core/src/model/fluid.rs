use super::{BakedQuad, Face, RenderLayer};
use glam::IVec3;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fluid {
    Water,
    Lava,
}

pub fn fluid_of(state: &str) -> Option<(Fluid, u8)> {
    let id = crate::blockstate::base_id(state);
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    let props = crate::blockstate::properties(state);
    match id {
        "water" => Some((
            Fluid::Water,
            props.get("level").and_then(|v| v.parse().ok()).unwrap_or(0),
        )),
        "lava" => Some((
            Fluid::Lava,
            props.get("level").and_then(|v| v.parse().ok()).unwrap_or(0),
        )),
        "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" | "bubble_column" => {
            Some((Fluid::Water, 0))
        }
        _ if props.get("waterlogged").is_some_and(|v| v == "true") => Some((Fluid::Water, 0)),
        _ => None,
    }
}

pub fn mesh_fluid(
    fluid: Fluid,
    level: u8,
    neighbor: impl Fn(IVec3) -> Option<(Fluid, u8, bool)>,
) -> Vec<BakedQuad> {
    // No corner heights are needed when all six faces are hidden.
    let covered = |p| neighbor(p).is_some_and(|(f, _, solid)| f == fluid || solid);
    if neighbor(IVec3::Y).is_some_and(|(f, _, _)| f == fluid)
        && [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z, IVec3::NEG_Y]
            .into_iter()
            .all(covered)
    {
        return Vec::new();
    }
    let height = |level: u8| {
        if level >= 8 {
            1.0
        } else {
            f32::from(8 - level) / 9.0
        }
    };
    let same = |p| neighbor(p).is_some_and(|(f, _, _)| f == fluid);
    let cell_height = |p: IVec3| -> Option<f32> {
        let l = if p == IVec3::ZERO {
            level
        } else {
            match neighbor(p) {
                Some((f, l, _)) if f == fluid => l,
                _ => return None,
            }
        };
        Some(if same(p + IVec3::Y) { 1.0 } else { height(l) })
    };
    let corner = |x: i32, z: i32| {
        let mut sum = 0.0;
        let mut count = 0;
        for dx in [0, x] {
            for dz in [0, z] {
                if let Some(h) = cell_height(IVec3::new(dx, 0, dz)) {
                    sum += h;
                    count += 1;
                }
            }
        }
        sum / count as f32
    };
    let h = [corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)];
    let prefix = match fluid {
        Fluid::Water => "water",
        Fluid::Lava => "lava",
    };
    let tint = (fluid == Fluid::Water).then_some(0);
    let layer = if fluid == Fluid::Water {
        RenderLayer::Translucent
    } else {
        RenderLayer::Solid
    };
    let mut result = Vec::new();
    let mut add = |face, pos, normal, texture: &str, uv| {
        result.push(BakedQuad {
            pos,
            normal,
            uv,
            texture: Arc::from(format!("block/{prefix}_{texture}")),
            tint,
            layer,
            cull: Some(face),
            shade: true,
        })
    };
    let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    if !same(IVec3::Y) {
        let dx = h[1] + h[2] - h[0] - h[3];
        let dz = h[2] + h[3] - h[0] - h[1];
        let sloped = dx.abs() > 1e-6 || dz.abs() > 1e-6 || (h[0] - h[2]).abs() > 1e-6;
        let top_uv = if sloped {
            let angle = dz.atan2(dx) - std::f32::consts::FRAC_PI_2;
            let (sin, cos) = angle.sin_cos();
            uv.map(|[u, v]| {
                let (u, v) = (u - 0.5, v - 0.5);
                [
                    0.5 + (u * cos - v * sin) * 0.5,
                    0.5 + (u * sin + v * cos) * 0.5,
                ]
            })
        } else {
            uv
        };
        let normal = glam::Vec3::new(-dx, 2.0, -dz).normalize().to_array();
        add(
            Face::Up,
            [
                [0., h[0], 0.],
                [1., h[1], 0.],
                [1., h[2], 1.],
                [0., h[3], 1.],
            ],
            normal,
            if sloped { "flow" } else { "still" },
            top_uv,
        );
    }
    let sides = [
        (
            IVec3::X,
            Face::East,
            [[1., h[2], 1.], [1., h[1], 0.], [1., 0., 0.], [1., 0., 1.]],
            [1., 0., 0.],
        ),
        (
            IVec3::NEG_X,
            Face::West,
            [[0., h[0], 0.], [0., h[3], 1.], [0., 0., 1.], [0., 0., 0.]],
            [-1., 0., 0.],
        ),
        (
            IVec3::Z,
            Face::South,
            [[0., h[3], 1.], [1., h[2], 1.], [1., 0., 1.], [0., 0., 1.]],
            [0., 0., 1.],
        ),
        (
            IVec3::NEG_Z,
            Face::North,
            [[1., h[1], 0.], [0., h[0], 0.], [0., 0., 0.], [1., 0., 0.]],
            [0., 0., -1.],
        ),
        (
            IVec3::NEG_Y,
            Face::Down,
            [[0., 0., 1.], [1., 0., 1.], [1., 0., 0.], [0., 0., 0.]],
            [0., -1., 0.],
        ),
    ];
    for (p, face, pos, normal) in sides {
        if !neighbor(p).is_some_and(|(f, _, solid)| f == fluid || solid) {
            add(
                face,
                pos,
                normal,
                if face == Face::Down { "still" } else { "flow" },
                uv,
            );
        }
    }
    result
}

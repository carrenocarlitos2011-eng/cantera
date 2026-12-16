use crate::model::BakedQuad;
use glam::{Mat4, Vec3};
use std::sync::Arc;
#[derive(Debug, Clone, Copy)]
pub struct Cuboid {
    pub origin: Vec3,
    pub size: Vec3,
    pub uv: (u32, u32),
    pub inflate: f32,
    pub mirror: bool,
}
impl Cuboid {
    pub fn quads(
        &self,
        texture: &Arc<str>,
        tex_size: (u32, u32),
        transform: Mat4,
    ) -> Vec<BakedQuad> {
        let a = (self.origin - Vec3::splat(self.inflate)) / 16.;
        let b = (self.origin + self.size + Vec3::splat(self.inflate)) / 16.;
        let (x, y, z) = (a.x, a.y, a.z);
        let (xx, yy, zz) = (b.x, b.y, b.z);
        let (u, v) = (self.uv.0 as f32, self.uv.1 as f32);
        let (w, h, d) = (self.size.x, self.size.y, self.size.z);
        let faces = [
            (
                [[xx, yy, zz], [xx, yy, z], [xx, y, z], [xx, y, zz]],
                [1., 0., 0.],
                [u, v + d, u + d, v + d + h],
            ),
            (
                [[xx, yy, z], [x, yy, z], [x, y, z], [xx, y, z]],
                [0., 0., -1.],
                [u + d, v + d, u + d + w, v + d + h],
            ),
            (
                [[x, yy, z], [x, yy, zz], [x, y, zz], [x, y, z]],
                [-1., 0., 0.],
                [u + d + w, v + d, u + 2. * d + w, v + d + h],
            ),
            (
                [[x, yy, zz], [xx, yy, zz], [xx, y, zz], [x, y, zz]],
                [0., 0., 1.],
                [u + 2. * d + w, v + d, u + 2. * d + 2. * w, v + d + h],
            ),
            (
                [[x, yy, z], [xx, yy, z], [xx, yy, zz], [x, yy, zz]],
                [0., 1., 0.],
                [u + d, v, u + d + w, v + d],
            ),
            (
                [[x, y, zz], [xx, y, zz], [xx, y, z], [x, y, z]],
                [0., -1., 0.],
                [u + d + w, v, u + d + 2. * w, v + d],
            ),
        ];
        faces
            .into_iter()
            .map(|(points, normal, [u1, v1, u2, v2])| {
                let (u1, u2) = if self.mirror { (u2, u1) } else { (u1, u2) };
                let pos =
                    points.map(|p| transform.transform_point3(Vec3::from_array(p)).to_array());
                let uv = [[u2, v1], [u1, v1], [u1, v2], [u2, v2]]
                    .map(|[u, v]| [u / tex_size.0 as f32, v / tex_size.1 as f32]);
                let normal = transform
                    .inverse()
                    .transpose()
                    .transform_vector3(Vec3::from_array(normal))
                    .normalize_or_zero()
                    .to_array();
                BakedQuad {
                    pos,
                    uv,
                    normal,
                    texture: texture.clone(),
                    tint: None,
                    cull: None,
                    shade: true,
                    layer: crate::model::RenderLayer::Solid,
                }
            })
            .collect()
    }
}

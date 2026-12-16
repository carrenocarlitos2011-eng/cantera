use super::*;
pub fn bake(_state: &str) -> crate::model::BakedModel {
    model(
        &[cube(
            [5., 5., 5.],
            [6., 6., 6.],
            (0, 0),
            "entity/conduit/base",
        )],
        glam::Mat4::IDENTITY,
    )
}

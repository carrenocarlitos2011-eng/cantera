use super::*;
pub fn bake(_state: &str) -> crate::model::BakedModel {
    let tex = "entity/enchanting_table_book";
    let boxes = [
        cube([2., 8., 3.], [6., 1., 10.], (0, 0), tex),
        cube([8., 8., 3.], [6., 1., 10.], (0, 0), tex),
        cube([1., 7., 3.], [1., 2., 10.], (0, 0), tex),
    ];
    model(&boxes, glam::Mat4::IDENTITY)
}

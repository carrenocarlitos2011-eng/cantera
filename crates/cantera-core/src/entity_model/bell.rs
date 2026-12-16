use super::*;
pub fn bake(state: &str) -> crate::model::BakedModel {
    let tex = "entity/bell/bell_body";
    let boxes = [
        cube([5., 5., 5.], [6., 7., 6.], (0, 0), tex),
        cube([4., 3., 4.], [8., 2., 8.], (0, 0), tex),
    ];
    model(&boxes, facing(state))
}

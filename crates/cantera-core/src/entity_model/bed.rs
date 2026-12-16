use super::*;
pub fn bake(state: &str) -> crate::model::BakedModel {
    let p = crate::blockstate::properties(state);
    let id = crate::blockstate::base_id(state);
    let color = id
        .strip_prefix("minecraft:")
        .unwrap_or(id)
        .strip_suffix("_bed")
        .unwrap_or("red");
    let part = p.get("part").map(String::as_str).unwrap_or("foot");
    let mut boxes = vec![cube(
        [0., 0., 0.],
        [16., 16., 6.],
        (0, 0),
        &format!("entity/bed/{color}"),
    )];
    if part == "foot" {
        boxes[0].0.origin.z = 10.;
    }
    for (x, z) in [(0., 0.), (13., 0.), (0., 13.), (13., 13.)] {
        boxes.push(cube(
            [x, 0., z],
            [3., 3., 3.],
            (50, 0),
            &format!("entity/bed/{color}"),
        ));
    }
    model(&boxes, facing(state))
}

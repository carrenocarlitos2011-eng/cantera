use super::{cube, EntityData};
use crate::model::BakedModel;

pub(crate) fn bake(
    state: &str,
    data: &EntityData,
    mut exists: impl FnMut(&str) -> bool,
) -> BakedModel {
    let base = "entity/decorated_pot/decorated_pot_base";
    let side = "entity/decorated_pot/decorated_pot_side";
    let boxes = vec![
        cube([1., 0., 1.], [14., 16., 14.], (0, 0), base),
        cube([5., 16., 5.], [6., 1., 6.], (0, 0), base),
    ];
    let transform = super::facing(state);
    let mut model = super::model(&boxes, transform);
    model.quads.drain(..4);
    let cube = cube([1., 0., 1.], [14., 16., 14.], (0, 0), side);
    let faces = cube.0.quads(&cube.1, (16, 16), transform);
    for (index, face) in [3usize, 2, 0, 1].into_iter().enumerate() {
        let mut q = faces[face].clone();
        q.uv = [[1., 0.], [0., 0.], [0., 1.], [1., 1.]];
        if let Some(name) = data.sherds[index]
            .as_deref()
            .and_then(|s| s.strip_prefix("minecraft:").or(Some(s)))
            .and_then(|s| s.strip_suffix("_pottery_sherd"))
        {
            if !name.is_empty() && name.bytes().all(|c| c.is_ascii_lowercase() || c == b'_') {
                let texture = format!("entity/decorated_pot/{name}_pottery_pattern");
                if exists(&texture) {
                    q.texture = texture.into();
                }
            }
        }
        model.quads.push(q);
    }
    model
}

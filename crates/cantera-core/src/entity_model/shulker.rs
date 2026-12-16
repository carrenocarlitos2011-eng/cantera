use super::*;
pub fn bake(state: &str) -> crate::model::BakedModel {
    let id = crate::blockstate::base_id(state);
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    let color = name.strip_suffix("_shulker_box").unwrap_or(name);
    let tex = if color == "shulker" {
        "entity/shulker/shulker".to_string()
    } else {
        format!("entity/shulker/shulker_{color}")
    };
    let boxes = [
        cube([0., 0., 0.], [16., 8., 16.], (0, 28), &tex),
        cube([0., 8., 0.], [16., 12., 16.], (0, 0), &tex),
    ];
    model(&boxes, facing(state))
}

use super::*;
use std::sync::Arc;
pub fn bake(state: &str) -> crate::model::BakedModel {
    let p = crate::blockstate::properties(state);
    let id = crate::blockstate::base_id(state);
    let typ = p.get("type").map(String::as_str).unwrap_or("single");
    let suffix = if typ == "single" {
        ""
    } else if typ == "left" {
        "_left"
    } else {
        "_right"
    };
    let stem = if id.contains("ender_chest") {
        "ender"
    } else if id.contains("trapped") {
        "trapped"
    } else if id.contains("copper") {
        "copper"
    } else {
        "normal"
    };
    let tex: Arc<str> = Arc::from(format!("entity/chest/{stem}{suffix}"));
    let w = if typ == "single" { 14. } else { 15. };
    let boxes = [
        cube([(16. - w) / 2., 0., 1.], [w, 10., 14.], (0, 19), &tex),
        cube([(16. - w) / 2., 10., 1.], [w, 5., 14.], (0, 0), &tex),
        cube([7., 10., 0.], [2., 4., 1.], (0, 0), &tex),
    ];
    model(&boxes, facing(state))
}

use super::*;
use crate::model::BakedCache;
use crate::NoReport;
use std::sync::Arc;

fn bake(state: &str) -> Arc<crate::model::BakedModel> {
    BakedCache::new(&[], &[], Arc::new(NoReport))
        .unwrap()
        .get_entity(state, &EntityData::default())
}
fn textures(state: &str) -> Vec<String> {
    bake(state)
        .quads
        .iter()
        .map(|q| q.texture.to_string())
        .collect()
}
#[test]
fn chest_snapshot_and_facing() {
    let north = bake("minecraft:chest[facing=north]");
    let south = bake("minecraft:chest[facing=south]");
    assert_eq!(north.quads.len(), 18);
    assert_eq!(
        north.quads[0].pos,
        [
            [0.9375, 0.625, 0.9375],
            [0.9375, 0.625, 0.0625],
            [0.9375, 0.0, 0.0625],
            [0.9375, 0.0, 0.9375]
        ]
    );
    assert_ne!(north, south);
    assert!(textures("minecraft:chest")
        .iter()
        .all(|t| t.starts_with("entity/chest/normal")));
}
#[test]
fn double_chest_halves_use_left_right_textures() {
    for (ty, suffix) in [("left", "left"), ("right", "right")] {
        let ts = textures(&format!("minecraft:chest[type={ty}]"));
        assert!(ts.iter().all(|t| t.ends_with(suffix)));
    }
}
#[test]
fn bed_head_and_foot_differ_and_dyes_have_texture_names() {
    assert_eq!(
        textures("minecraft:red_bed[part=head]")[0],
        "entity/bed/red"
    );
    assert_ne!(
        bake("minecraft:red_bed[part=head]"),
        bake("minecraft:red_bed[part=foot]")
    );
    for dye in [
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
    ] {
        assert!(textures(&format!("minecraft:{dye}_bed"))
            .iter()
            .all(|t| t == &format!("entity/bed/{dye}")));
    }
}
#[test]
fn all_17_shulker_colors() {
    for color in [
        "shulker",
        "white_shulker_box",
        "orange_shulker_box",
        "magenta_shulker_box",
        "light_blue_shulker_box",
        "yellow_shulker_box",
        "lime_shulker_box",
        "pink_shulker_box",
        "gray_shulker_box",
        "light_gray_shulker_box",
        "cyan_shulker_box",
        "purple_shulker_box",
        "blue_shulker_box",
        "brown_shulker_box",
        "green_shulker_box",
        "red_shulker_box",
        "black_shulker_box",
    ] {
        let t = textures(&format!("minecraft:{color}"));
        assert_eq!(t.len(), 12);
        assert!(t.iter().all(|t| t.starts_with("entity/shulker/shulker")));
    }
}
#[test]
fn copper_chest_variants_map_to_texture() {
    for color in [
        "copper",
        "exposed_copper",
        "weathered_copper",
        "oxidized_copper",
        "waxed_copper",
        "waxed_exposed_copper",
        "waxed_weathered_copper",
        "waxed_oxidized_copper",
    ] {
        assert!(textures(&format!("minecraft:{color}_chest"))
            .iter()
            .all(|t| t.starts_with("entity/chest/copper")));
    }
}

#[test]
fn facing_rotates_entity_models_toward_the_requested_side() {
    let north = bake("minecraft:chest[facing=north]");
    let east = bake("minecraft:chest[facing=east]");
    let bounds = |m: &crate::model::BakedModel| {
        let points = m.quads.iter().flat_map(|q| q.pos);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for point in points {
            for axis in 0..3 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        (min, max)
    };
    let (north_min, north_max) = bounds(&north);
    let (east_min, east_max) = bounds(&east);
    assert!((north_min[0] - east_min[2]).abs() < 1e-6);
    assert!((north_max[0] - east_max[2]).abs() < 1e-6);
    assert!((north_min[2] - (1. - east_max[0])).abs() < 1e-6);
    assert!((north_max[2] - (1. - east_min[0])).abs() < 1e-6);
}

#[test]
fn shulker_facing_rotates_its_model() {
    assert_ne!(
        bake("minecraft:shulker_box[facing=north]"),
        bake("minecraft:shulker_box[facing=east]")
    );
}
#[test]
fn bell_conduit_and_books_have_expected_geometry_and_texture() {
    for (state, count, prefix) in [
        ("minecraft:bell", 12, "entity/bell/bell_body"),
        ("minecraft:conduit", 6, "entity/conduit/base"),
        ("minecraft:lectern", 18, "entity/enchanting_table_book"),
        (
            "minecraft:enchanting_table",
            18,
            "entity/enchanting_table_book",
        ),
    ] {
        let m = bake(state);
        assert_eq!(m.quads.len(), count);
        assert!(m.quads.iter().all(|q| q.texture.starts_with(prefix)));
    }
}

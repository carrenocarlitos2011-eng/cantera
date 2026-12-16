use super::*;
use crate::entity_model::dynamic::DynamicTextures;

fn head(state: &str, data: &EntityData, dir: &std::path::Path) -> crate::model::BakedModel {
    skull::bake(state, data, dir, &DynamicTextures::default())
}

#[test]
fn skull_variants_textures() {
    let dir = tempfile::tempdir().unwrap();
    for (id, texture) in [
        ("skeleton_skull", "skeleton/skeleton"),
        ("wither_skeleton_skull", "skeleton/wither_skeleton"),
        ("zombie_head", "zombie/zombie"),
        ("creeper_head", "creeper/creeper"),
        ("dragon_head", "enderdragon/dragon"),
        ("piglin_head", "piglin/piglin"),
        ("player_head", "player/wide/steve"),
    ] {
        let model = head(id, &EntityData::default(), dir.path());
        assert!(model
            .quads
            .iter()
            .all(|q| q.texture.as_ref() == format!("entity/{texture}")));
    }
}
fn skin_file(dir: &std::path::Path, height: u32) {
    std::fs::create_dir_all(dir.join("skins")).unwrap();
    image::RgbaImage::new(64, height)
        .save(dir.join("skins/2b17fe38b72817d393da0acf859ee6f1d97b3308.png"))
        .unwrap();
}
fn skin_data() -> EntityData {
    EntityData {
        skin: Some("https://example.com/skin".into()),
        ..Default::default()
    }
}
#[test]
fn player_head_cached_skin_used() {
    let dir = tempfile::tempdir().unwrap();
    skin_file(dir.path(), 64);
    assert!(head("player_head", &skin_data(), dir.path()).quads[0]
        .texture
        .starts_with("cantera:dyn/"));
}
#[test]
fn player_head_missing_skin_is_steve() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        &*head("player_head", &skin_data(), dir.path()).quads[0].texture,
        "entity/player/wide/steve"
    );
}
#[test]
fn legacy_64x32_skin_ok() {
    let dir = tempfile::tempdir().unwrap();
    skin_file(dir.path(), 32);
    let model = head("player_head", &skin_data(), dir.path());
    assert!(model.quads[0].texture.starts_with("cantera:dyn/"));
    assert!(model.quads[0].uv.iter().any(|uv| uv[1] == 0.25));
}
#[test]
fn malformed_profile_is_steve() {
    let dir = tempfile::tempdir().unwrap();
    let value = fastnbt::Value::Compound([("profile".into(), fastnbt::Value::Int(1))].into());
    let data = EntityData::from_nbt(&value, 4325);
    assert_eq!(
        &*head("player_head", &data, dir.path()).quads[0].texture,
        "entity/player/wide/steve"
    );
}
#[test]
fn wall_skull_offset_by_facing() {
    let dir = tempfile::tempdir().unwrap();
    let n = head(
        "skeleton_wall_skull[facing=north]",
        &EntityData::default(),
        dir.path(),
    );
    let s = head(
        "skeleton_wall_skull[facing=south]",
        &EntityData::default(),
        dir.path(),
    );
    assert_ne!(n.quads[0].pos, s.quads[0].pos);
    assert!(n.quads.iter().flat_map(|q| q.pos).any(|p| p[2] == 1.));
}
#[test]
fn pot_sherds_order() {
    let data = EntityData {
        sherds: [
            Some("minecraft:angler_pottery_sherd".into()),
            Some("minecraft:archer_pottery_sherd".into()),
            Some("minecraft:arms_up_pottery_sherd".into()),
            Some("minecraft:blade_pottery_sherd".into()),
        ],
        ..Default::default()
    };
    let model = pot::bake("decorated_pot[facing=north]", &data, |_| true);
    for (normal, name) in [
        ([0., 0., 1.], "angler"),
        ([-1., 0., 0.], "archer"),
        ([1., 0., 0.], "arms_up"),
        ([0., 0., -1.], "blade"),
    ] {
        assert!(model
            .quads
            .iter()
            .any(|q| q.normal == normal && q.texture.contains(name)));
    }
}
#[test]
fn pot_without_sherds_uses_side() {
    let model = pot::bake("decorated_pot", &EntityData::default(), |_| true);
    assert_eq!(
        model
            .quads
            .iter()
            .filter(|q| q.texture.ends_with("decorated_pot_side"))
            .count(),
        4
    );
    assert!(model
        .quads
        .iter()
        .filter(|q| q.texture.ends_with("decorated_pot_side"))
        .all(|q| q.uv.iter().flatten().all(|v| (0.0..=1.0).contains(v))));
}
#[test]
fn unknown_sherd_falls_back_to_side() {
    let data = EntityData {
        sherds: [
            Some("minecraft:unknown_pottery_sherd".into()),
            None,
            None,
            None,
        ],
        ..Default::default()
    };
    let model = pot::bake("decorated_pot", &data, |_| false);
    assert_eq!(
        model
            .quads
            .iter()
            .filter(|q| q.texture.ends_with("decorated_pot_side"))
            .count(),
        4
    );
}

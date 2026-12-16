use crate::entity_model::EntityData;
use crate::model::BakedCache;
use std::sync::Arc;

fn fixture() -> (
    tempfile::TempDir,
    BakedCache,
    Arc<crate::report::CollectReport>,
) {
    let dir = tempfile::tempdir().unwrap();
    let mut zip = crate::assets::test_jar::Zip::new();
    let solid = crate::assets::test_jar::png(64, 64, &vec![[255, 255, 255, 255]; 4096]);
    for name in [
        "banner_base",
        "banner/base",
        "banner/cross",
        "banner/stripe_bottom",
    ] {
        zip.file(
            &format!("assets/minecraft/textures/entity/{name}.png"),
            &solid,
        );
    }
    let path = zip.finish(dir.path(), "banner.jar");
    let report = Arc::new(crate::report::CollectReport::default());
    let cache = BakedCache::new(&[path], &[], report.clone()).unwrap();
    (dir, cache, report)
}
fn texture(cache: &BakedCache, state: &str, patterns: &[(&str, &str)]) -> Arc<image::RgbaImage> {
    let data = EntityData {
        patterns: patterns
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        ..Default::default()
    };
    let model = cache.get_entity(state, &data);
    cache
        .dynamic()
        .get(&model.quads[0].texture)
        .expect("dynamic banner texture")
}
#[test]
fn base_color_tints_cloth() {
    let (_d, c, _) = fixture();
    let p = texture(&c, "minecraft:red_banner", &[]).get_pixel(2, 2).0;
    assert_eq!(p, [0xb0, 0x2e, 0x26, 255]);
}
#[test]
fn pattern_layers_in_order() {
    let (_d, c, _) = fixture();
    let p = texture(
        &c,
        "minecraft:white_banner",
        &[("cross", "red"), ("stripe_bottom", "blue")],
    )
    .get_pixel(2, 2)
    .0;
    assert_eq!(p, [0x3c, 0x44, 0xaa, 255]);
}
#[test]
fn more_than_16_patterns_truncates() {
    let (_d, c, _) = fixture();
    let mut patterns = vec![("cross", "red"); 16];
    patterns.push(("cross", "blue"));
    assert_eq!(
        texture(&c, "minecraft:white_banner", &patterns)
            .get_pixel(2, 2)
            .0,
        [0xb0, 0x2e, 0x26, 255]
    );
}
#[test]
fn unknown_pattern_skipped_with_warning() {
    let (_d, c, r) = fixture();
    let a = texture(&c, "minecraft:white_banner", &[("future_unknown", "red")]);
    let b = texture(&c, "minecraft:white_banner", &[]);
    assert_eq!(a, b);
    assert_eq!(r.warnings().len(), 1);
}
#[test]
fn same_patterns_share_texture() {
    let (_d, c, _) = fixture();
    let a = texture(&c, "minecraft:red_banner[rotation=0]", &[("cross", "blue")]);
    let b = texture(&c, "minecraft:red_banner[rotation=1]", &[("cross", "blue")]);
    assert!(Arc::ptr_eq(&a, &b));
}
#[test]
fn wall_banner_faces_facing() {
    let (_d, c, _) = fixture();
    let a = c.get_entity(
        "minecraft:red_wall_banner[facing=north]",
        &EntityData::default(),
    );
    let b = c.get_entity(
        "minecraft:red_wall_banner[facing=east]",
        &EntityData::default(),
    );
    assert_eq!(a.quads.len(), 12);
    assert_ne!(a.quads[1].normal, b.quads[1].normal);
}
#[test]
fn standing_rotation_16_steps() {
    let (_d, c, _) = fixture();
    let mut normals = std::collections::HashSet::new();
    for r in 0..16 {
        let m = c.get_entity(
            &format!("minecraft:red_banner[rotation={r}]"),
            &EntityData::default(),
        );
        assert_eq!(m.quads.len(), 18);
        let n = m.quads[1].normal;
        normals.insert(((n[0] * 1000.).round() as i32, (n[2] * 1000.).round() as i32));
    }
    assert_eq!(normals.len(), 16);
}
#[test]
fn banner_pattern_names_cover_entities_table() {
    let names = [
        "base",
        "square_bottom_left",
        "square_bottom_right",
        "square_top_left",
        "square_top_right",
        "stripe_bottom",
        "stripe_top",
        "stripe_left",
        "stripe_right",
        "stripe_center",
        "stripe_middle",
        "stripe_downright",
        "stripe_downleft",
        "small_stripes",
        "cross",
        "straight_cross",
        "triangle_bottom",
        "triangle_top",
        "triangles_bottom",
        "triangles_top",
        "diagonal_left",
        "diagonal_up_right",
        "diagonal_up_left",
        "diagonal_right",
        "circle",
        "rhombus",
        "half_vertical",
        "half_horizontal",
        "half_vertical_right",
        "half_horizontal_bottom",
        "border",
        "curly_border",
        "gradient",
        "gradient_up",
        "bricks",
        "globe",
        "creeper",
        "skull",
        "flower",
        "mojang",
    ];
    for name in names {
        assert_eq!(
            super::banner::pattern_texture(name).as_deref(),
            Some(format!("entity/banner/{name}").as_str())
        );
    }
}

//! Infrastructure for block entity models.
pub mod banner;
pub mod bed;
pub mod bell;
pub mod book;
pub mod chest;
pub mod conduit;
pub mod dynamic;
pub mod part;
pub mod pot;
pub mod shulker;
pub mod skull;
use std::sync::Arc;
#[cfg(test)]
mod task2_tests;
#[cfg(test)]
mod task5_tests;

pub(crate) fn model(
    boxes: &[(part::Cuboid, Arc<str>)],
    transform: glam::Mat4,
) -> crate::model::BakedModel {
    let quads = boxes
        .iter()
        .flat_map(|(b, t)| b.quads(t, (64, 64), transform))
        .collect();
    crate::model::BakedModel {
        quads,
        boxes: Vec::new(),
        occludes: [false; 6],
        full_cube: false,
        translucent_hint: false,
    }
}
pub(crate) fn cube(
    origin: [f32; 3],
    size: [f32; 3],
    uv: (u32, u32),
    texture: &str,
) -> (part::Cuboid, Arc<str>) {
    (
        part::Cuboid {
            origin: glam::Vec3::from_array(origin),
            size: glam::Vec3::from_array(size),
            uv,
            inflate: 0.,
            mirror: false,
        },
        Arc::from(texture),
    )
}
pub(crate) fn facing(state: &str) -> glam::Mat4 {
    let properties = crate::blockstate::properties(state);
    let id = properties
        .get("facing")
        .map(String::as_str)
        .unwrap_or("north");
    let angle = match id {
        "east" => -std::f32::consts::FRAC_PI_2,
        "south" => std::f32::consts::PI,
        "west" => std::f32::consts::FRAC_PI_2,
        _ => 0.,
    };
    glam::Mat4::from_translation(glam::Vec3::splat(0.5))
        * glam::Mat4::from_rotation_y(angle)
        * glam::Mat4::from_translation(glam::Vec3::splat(-0.5))
}

/// Replace an entity model whose baked texture is absent from the active asset
/// layers with the block's particle box. Kept at the shared entity boundary so
/// every entity renderer gets identical missing asset behavior.
pub(crate) fn missing_texture_fallback(
    model: &mut crate::model::BakedModel,
    particle_box: crate::model::BakedModel,
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    let missing = model
        .quads
        .iter()
        .map(|quad| quad.texture.as_ref())
        .find(|texture| !texture.starts_with("cantera:dyn/") && !exists(texture))?
        .to_owned();
    *model = particle_box;
    Some(missing)
}

use fastnbt::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct EntityData {
    pub text_front: [String; 4],
    pub text_back: [String; 4],
    pub color_front: Option<String>,
    pub color_back: Option<String>,
    pub glow_front: bool,
    pub glow_back: bool,
    pub patterns: Vec<(String, String)>,
    pub base_color: Option<String>,
    pub skin: Option<String>,
    pub sherds: [Option<String>; 4],
    pub custom_name: Option<String>,
}
const DYES: [&str; 16] = [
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
];
const PATTERNS: [(&str, &str); 40] = [
    ("b", "base"),
    ("bl", "square_bottom_left"),
    ("br", "square_bottom_right"),
    ("tl", "square_top_left"),
    ("tr", "square_top_right"),
    ("bs", "stripe_bottom"),
    ("ts", "stripe_top"),
    ("ls", "stripe_left"),
    ("rs", "stripe_right"),
    ("cs", "stripe_center"),
    ("ms", "stripe_middle"),
    ("drs", "stripe_downright"),
    ("dls", "stripe_downleft"),
    ("ss", "small_stripes"),
    ("cr", "cross"),
    ("sc", "straight_cross"),
    ("bt", "triangle_bottom"),
    ("tt", "triangle_top"),
    ("bts", "triangles_bottom"),
    ("tts", "triangles_top"),
    ("ld", "diagonal_left"),
    ("rd", "diagonal_up_right"),
    ("lud", "diagonal_up_left"),
    ("rud", "diagonal_right"),
    ("mc", "circle"),
    ("mr", "rhombus"),
    ("vh", "half_vertical"),
    ("hh", "half_horizontal"),
    ("vhr", "half_vertical_right"),
    ("hhb", "half_horizontal_bottom"),
    ("bo", "border"),
    ("cbo", "curly_border"),
    ("gra", "gradient"),
    ("gru", "gradient_up"),
    ("bri", "bricks"),
    ("glb", "globe"),
    ("cre", "creeper"),
    ("sku", "skull"),
    ("flo", "flower"),
    ("moj", "mojang"),
];
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if let Value::Compound(m) = v {
        m.get(key)
    } else {
        None
    }
}
fn string(v: Option<&Value>) -> Option<&str> {
    if let Some(Value::String(s)) = v {
        Some(s)
    } else {
        None
    }
}
fn component(v: &Value, old: bool) -> String {
    match v {
        Value::String(s) if old => serde_json::from_str::<serde_json::Value>(s)
            .ok()
            .map(|v| json_text(&v))
            .unwrap_or_default(),
        Value::String(s) => s.clone(),
        Value::Compound(m) => {
            let mut s = string(m.get("text")).unwrap_or("").to_string();
            if let Some(Value::List(extra)) = m.get("extra") {
                for v in extra {
                    s.push_str(&component(v, false));
                }
            }
            s
        }
        Value::List(items) => items.iter().map(|v| component(v, false)).collect(),
        _ => String::new(),
    }
}
fn json_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => a.iter().map(json_text).collect(),
        serde_json::Value::Object(m) => {
            let mut s = m
                .get("text")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(v) = m.get("extra") {
                s.push_str(&json_text(v));
            }
            s
        }
        _ => String::new(),
    }
}
fn color(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.trim_start_matches("minecraft:").to_string()),
        Some(Value::Int(i)) => usize::try_from(*i)
            .ok()
            .and_then(|i| DYES.get(i))
            .map(|s| s.to_string()),
        _ => None,
    }
}
impl EntityData {
    pub fn from_nbt(v: &Value, data_version: i32) -> Self {
        let mut out = Self::default();
        for (name, lines, col, glow) in [
            (
                "front_text",
                &mut out.text_front,
                &mut out.color_front,
                &mut out.glow_front,
            ),
            (
                "back_text",
                &mut out.text_back,
                &mut out.color_back,
                &mut out.glow_back,
            ),
        ] {
            if let Some(side) = field(v, name) {
                if let Some(Value::List(messages)) = field(side, "messages") {
                    for (dst, src) in lines.iter_mut().zip(messages) {
                        *dst = component(src, data_version < 4325);
                    }
                }
                *col = color(field(side, "color"));
                *glow = matches!(field(side,"has_glowing_text"),Some(Value::Byte(x)) if *x != 0);
            }
        }
        if field(v, "front_text").is_none() {
            for (i, dst) in out.text_front.iter_mut().enumerate() {
                if let Some(line) = field(v, &format!("Text{}", i + 1)) {
                    *dst = component(line, data_version < 4325);
                }
            }
            out.color_front = color(field(v, "Color"));
            out.glow_front = matches!(field(v,"GlowingText"),Some(Value::Byte(x)) if *x != 0);
        }
        let key = if data_version >= 3837 {
            "patterns"
        } else {
            "Patterns"
        };
        if let Some(Value::List(patterns)) = field(v, key) {
            for p in patterns {
                let (pk, ck) = if data_version >= 3837 {
                    ("pattern", "color")
                } else {
                    ("Pattern", "Color")
                };
                if let (Some(pattern), Some(color)) = (string(field(p, pk)), color(field(p, ck))) {
                    let pattern = pattern.strip_prefix("minecraft:").unwrap_or(pattern);
                    let pattern = PATTERNS
                        .iter()
                        .find(|(code, _)| *code == pattern)
                        .map_or(pattern, |(_, name)| *name);
                    out.patterns.push((pattern.to_string(), color));
                }
            }
        }
        out.base_color = color(field(v, "base_color").or_else(|| field(v, "Base")));
        if let Some(Value::List(sherds)) = field(v, "sherds").or_else(|| field(v, "Sherds")) {
            for (dst, src) in out.sherds.iter_mut().zip(sherds) {
                *dst = string(Some(src)).map(str::to_owned);
            }
        }
        out.custom_name = field(v, "CustomName")
            .or_else(|| field(v, "custom_name"))
            .map(|x| component(x, data_version < 4325));
        let profile = field(v, "profile").or_else(|| field(v, "SkullOwner"));
        fn find_skin(v: &Value) -> Option<String> {
            match v {
                Value::String(s) => skin_url(s),
                Value::List(a) => a.iter().find_map(find_skin),
                Value::Compound(m) => m
                    .get("value")
                    .or_else(|| m.get("Value"))
                    .and_then(find_skin)
                    .or_else(|| m.get("textures").and_then(find_skin))
                    .or_else(|| {
                        m.get("properties")
                            .or_else(|| m.get("Properties"))
                            .and_then(find_skin)
                    }),
                _ => None,
            }
        }
        out.skin = profile.and_then(find_skin);
        out
    }
}
fn skin_url(s: &str) -> Option<String> {
    if s.starts_with("https://")
        || s.starts_with("http://")
        || (s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Some(s.to_owned());
    }
    let mut bytes = Vec::new();
    let mut bits = 0u32;
    let mut count = 0;
    for b in s.bytes() {
        let n = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(n);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    json.get("textures")?
        .get("SKIN")?
        .get("url")?
        .as_str()
        .map(str::to_owned)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntityKind {
    Chest,
    Bed,
    Sign,
    HangingSign,
    Banner,
    Skull,
    Shulker,
    Bell,
    Conduit,
    Lectern,
    EnchantingTable,
    DecoratedPot,
}
pub fn entity_kind(state: &str) -> Option<EntityKind> {
    let id = crate::blockstate::base_id(state);
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    if id.contains(':') {
        return None;
    }
    Some(if id.ends_with("hanging_sign") {
        EntityKind::HangingSign
    } else if id.ends_with("_sign") {
        EntityKind::Sign
    } else if id.ends_with("_banner") {
        EntityKind::Banner
    } else if id.ends_with("_bed") {
        EntityKind::Bed
    } else if id.ends_with("_shulker_box") || id == "shulker_box" || id == "shulker" {
        EntityKind::Shulker
    } else if id.ends_with("_head")
        || id.ends_with("_skull")
        || id.ends_with("_wall_head")
        || id.ends_with("_wall_skull")
    {
        EntityKind::Skull
    } else if id == "chest"
        || id == "trapped_chest"
        || id == "ender_chest"
        || id.ends_with("copper_chest")
    {
        EntityKind::Chest
    } else {
        match id {
            "bell" => EntityKind::Bell,
            "conduit" => EntityKind::Conduit,
            "lectern" => EntityKind::Lectern,
            "enchanting_table" => EntityKind::EnchantingTable,
            "decorated_pot" => EntityKind::DecoratedPot,
            _ => return None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fastnbt::Value;
    use glam::{Mat4, Vec3};
    use std::sync::Arc;
    fn compound(v: Vec<(&str, Value)>) -> Value {
        Value::Compound(v.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }
    fn string(s: &str) -> Value {
        Value::String(s.into())
    }
    #[test]
    fn entity_data_from_nbt_old_and_new_formats() {
        for (version, line) in [(3700, r#"{"text":"hello"}"#), (4325, "hello")] {
            let nbt = compound(vec![(
                "front_text",
                compound(vec![
                    ("messages", Value::List(vec![string(line)])),
                    ("color", string("red")),
                    ("has_glowing_text", Value::Byte(1)),
                ]),
            )]);
            let data = EntityData::from_nbt(&nbt, version);
            assert_eq!(data.text_front[0], "hello");
            assert_eq!(data.color_front.as_deref(), Some("red"));
            assert!(data.glow_front);
        }
        let old = compound(vec![(
            "Patterns",
            Value::List(vec![compound(vec![
                ("Pattern", string("bs")),
                ("Color", Value::Int(14)),
            ])]),
        )]);
        let new = compound(vec![(
            "patterns",
            Value::List(vec![compound(vec![
                ("pattern", string("minecraft:stripe_bottom")),
                ("color", string("red")),
            ])]),
        )]);
        assert_eq!(
            EntityData::from_nbt(&old, 3700).patterns,
            EntityData::from_nbt(&new, 3837).patterns
        );
    }
    #[test]
    fn malformed_data_defaults_and_sherds_are_bounded() {
        assert_eq!(
            EntityData::from_nbt(&Value::Int(2), 4325),
            EntityData::default()
        );
        let data = compound(vec![
            (
                "sherds",
                Value::List(vec![
                    string("a"),
                    string("b"),
                    Value::Int(4),
                    string("d"),
                    string("extra"),
                ]),
            ),
            (
                "profile",
                compound(vec![(
                    "properties",
                    Value::List(vec![compound(vec![("value", string("invalid!"))])]),
                )]),
            ),
        ]);
        let parsed = EntityData::from_nbt(&data, 4325);
        assert_eq!(
            parsed.sherds,
            [Some("a".into()), Some("b".into()), None, Some("d".into())]
        );
        assert_eq!(parsed.skin, None);
    }
    #[test]
    fn component_text_preserves_extra() {
        let data = compound(vec![(
            "front_text",
            compound(vec![(
                "messages",
                Value::List(vec![compound(vec![
                    ("text", string("a")),
                    ("extra", Value::List(vec![string("b")])),
                ])]),
            )]),
        )]);
        assert_eq!(EntityData::from_nbt(&data, 4325).text_front[0], "ab");
    }
    #[test]
    fn entity_data_hash_stable() {
        use std::hash::{Hash, Hasher};
        let value = compound(vec![("CustomName", string(r#"{"text":"name"}"#))]);
        let hash = || {
            let mut h = rustc_hash::FxHasher::default();
            EntityData::from_nbt(&value, 3700).hash(&mut h);
            h.finish()
        };
        assert_eq!(hash(), hash());
    }
    #[test]
    fn cuboid_box_uv_matches_game_layout() {
        let c = part::Cuboid {
            origin: Vec3::ZERO,
            size: Vec3::new(2., 3., 4.),
            uv: (0, 0),
            inflate: 0.,
            mirror: false,
        };
        let q = c.quads(&Arc::from("texture"), (64, 64), Mat4::IDENTITY);
        assert_eq!(q.len(), 6);
        let bounds: Vec<_> = q
            .iter()
            .map(|q| {
                let xs = q.uv.map(|p| p[0] * 64.);
                let ys = q.uv.map(|p| p[1] * 64.);
                (
                    xs.into_iter().fold(f32::INFINITY, f32::min),
                    ys.into_iter().fold(f32::INFINITY, f32::min),
                    xs.into_iter().fold(f32::NEG_INFINITY, f32::max),
                    ys.into_iter().fold(f32::NEG_INFINITY, f32::max),
                )
            })
            .collect();
        for b in [
            (4., 0., 6., 4.),
            (6., 0., 8., 4.),
            (0., 4., 4., 7.),
            (4., 4., 6., 7.),
            (6., 4., 10., 7.),
            (10., 4., 12., 7.),
        ] {
            assert!(bounds.contains(&b), "{b:?} {bounds:?}");
        }
    }
    #[test]
    fn cuboid_mirror_flips_u() {
        let mut c = part::Cuboid {
            origin: Vec3::ZERO,
            size: Vec3::new(2., 3., 4.),
            uv: (0, 0),
            inflate: 0.,
            mirror: false,
        };
        let a = c.quads(&Arc::from("t"), (64, 64), Mat4::IDENTITY);
        c.mirror = true;
        let b = c.quads(&Arc::from("t"), (64, 64), Mat4::IDENTITY);
        assert_ne!(a, b);
    }
    #[test]
    fn cuboid_inflate_grows_symmetrically() {
        let c = part::Cuboid {
            origin: Vec3::ZERO,
            size: Vec3::splat(16.),
            uv: (0, 0),
            inflate: 1.,
            mirror: false,
        };
        let q = c.quads(&Arc::from("t"), (64, 64), Mat4::IDENTITY);
        assert!(q.iter().flat_map(|q| q.pos).any(|p| p[0] == -1. / 16.));
        assert!(q.iter().flat_map(|q| q.pos).any(|p| p[0] == 17. / 16.));
    }
    #[test]
    fn dynamic_texture_roundtrip() {
        let d = dynamic::DynamicTextures::default();
        let image = image::RgbaImage::new(2, 3);
        let name = d.insert(42, image.clone());
        assert_eq!(&*name, "cantera:dyn/2a");
        assert_eq!(&*d.get(&name).unwrap(), &image);
        assert!(d.get("missing").is_none());
    }
    proptest::proptest! {
        #[test]
        fn entity_quads_stay_in_cell(rotation in 0u8..16, facing in 0u8..4) {
            let state = format!("minecraft:chest[rotation={rotation},facing={}]", ["north","east","south","west"][facing as usize]);
            let cache = crate::model::BakedCache::new(&[], &[], Arc::new(crate::NoReport)).unwrap();
            let model = cache.get_entity(&state, &EntityData::default());
            for quad in &model.quads { for pos in quad.pos { for value in pos { proptest::prop_assert!((-0.5..=1.5).contains(&value)); } } }
        }
    }
    #[test]
    fn registry_recognizes_entity_families() {
        assert_eq!(
            entity_kind("minecraft:oak_wall_hanging_sign[facing=north]"),
            Some(EntityKind::HangingSign)
        );
        assert_eq!(entity_kind("minecraft:red_bed"), Some(EntityKind::Bed));
        assert_eq!(entity_kind("minecraft:stone"), None);
    }
}

#[cfg(test)]
mod banner_tests;
pub mod sign;

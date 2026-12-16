//! `colors build`: derive the block color table from Minecraft client jars
//! (plus optional resource packs layered on top, as the game does).

use crate::assets::{err, face_textures, open_zip, read_version, Layers};
use crate::blocks::{parse_palette_txt, BlockColor, BlockTable};
use crate::color::{linear_to_srgb8, srgb8_to_linear};
use crate::error::Result;
use crate::report::{Report, Stage};
use glam::Vec3;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// Colors measured independently for the six faces of a baked block model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceColors {
    pub faces: [[u8; 3]; 6],
    pub mean: [u8; 3],
    pub opacity: f32,
}

const FACE_ORDER: [crate::model::Face; 6] = [
    crate::model::Face::Down,
    crate::model::Face::Up,
    crate::model::Face::North,
    crate::model::Face::South,
    crate::model::Face::West,
    crate::model::Face::East,
];

/// Measure a full cube from its baked quads, weighting each texture sample by
/// the quad's area and alpha. Tint indices use Minecraft's default biome tint.
pub fn measure(cache: &crate::model::BakedCache, state: &str) -> Option<FaceColors> {
    let model = cache.get(state, 0);
    let mut sums = [Vec3::ZERO; 6];
    let mut weights = [0.0f32; 6];
    let mut areas = [0.0f32; 6];
    let mut alpha_sum = 0.0f32;
    let mut area_sum = 0.0f32;
    for quad in &model.quads {
        let normal = Vec3::from_array(quad.normal);
        let face = FACE_ORDER.iter().position(|f| {
            let d = match f {
                crate::model::Face::Down => Vec3::NEG_Y,
                crate::model::Face::Up => Vec3::Y,
                crate::model::Face::North => Vec3::NEG_Z,
                crate::model::Face::South => Vec3::Z,
                crate::model::Face::West => Vec3::NEG_X,
                crate::model::Face::East => Vec3::X,
            };
            normal.dot(d) > 0.999
        })?;
        let (mut color, alpha) = cache.texture_linear_color(&quad.texture)?;
        if alpha == 0.0 {
            continue;
        }
        let p = |i: usize| Vec3::from_array(quad.pos[i]);
        let area = (p(1) - p(0)).cross(p(3) - p(0)).length().max(1e-8);
        if quad.tint.is_some() {
            let tint = default_tint(state);
            color *= Vec3::new(
                srgb8_to_linear(tint[0]),
                srgb8_to_linear(tint[1]),
                srgb8_to_linear(tint[2]),
            );
        }
        let weighted = area * alpha;
        areas[face] += area;
        sums[face] += color * weighted;
        weights[face] += weighted;
        alpha_sum += area * alpha;
        area_sum += area;
    }
    let cube_faces = (0..6).all(|i| weights[i] > 0.0);
    if !cube_faces || (0..6).any(|i| (areas[i] - 1.0).abs() > 1e-4) {
        return None;
    }
    let convert = |c: Vec3| {
        [
            linear_to_srgb8(c.x),
            linear_to_srgb8(c.y),
            linear_to_srgb8(c.z),
        ]
    };
    let faces = std::array::from_fn(|i| convert(sums[i] / weights[i]));
    let mean_lin = (0..6).fold(Vec3::ZERO, |s, i| s + sums[i]) / weights.iter().sum::<f32>();
    Some(FaceColors {
        faces,
        mean: convert(mean_lin),
        opacity: (alpha_sum / area_sum).clamp(0.0, 1.0),
    })
}

fn default_tint(state: &str) -> [u8; 3] {
    if state.contains("water") {
        [0x3f, 0x76, 0xe4]
    } else if state.contains("leaves") {
        [0x48, 0xb5, 0x18]
    } else {
        [0x7c, 0xbd, 0x6b]
    }
}

/// Build measured colors for every catalog block with a measurable default state.
pub fn table_from_catalog(catalog: &crate::catalog::BlockCatalog) -> BlockTable {
    catalog.measured_colors().clone()
}

pub(crate) fn measure_catalog_uncached(catalog: &crate::catalog::BlockCatalog) -> BlockTable {
    use rayon::prelude::*;
    let blocks: Vec<_> = catalog
        .blocks()
        .par_iter()
        .filter_map(|block| {
            let cache = catalog.baked()?;
            let state = if block.info.properties.is_empty() {
                block.info.id.clone()
            } else {
                format!(
                    "{}[{}]",
                    block.info.id,
                    block
                        .info
                        .properties
                        .iter()
                        .filter_map(|(k, v)| { default_property(k, v).map(|x| format!("{k}={x}")) })
                        .collect::<Vec<_>>()
                        .join(",")
                )
            };
            let colors = measure(cache, &state)?;
            Some(BlockColor {
                id: block.info.id.clone(),
                rgb: colors.mean,
                faces: Some(colors.faces),
                opacity: Some(colors.opacity),
                added: block.info.added.clone(),
            })
        })
        .collect();
    BlockTable {
        format: 1,
        generated_from: catalog
            .jars()
            .iter()
            .filter_map(|p| crate::textures::jar_version(p).ok().map(|v| v.0))
            .collect(),
        blocks,
    }
}

fn default_property<'a>(name: &str, values: &'a [String]) -> Option<&'a str> {
    let preferred = match name {
        "axis" => "y",
        "facing" => "north",
        "rotation" | "age" | "distance" | "level" => "0",
        "half" | "type" | "part" => "bottom",
        "hinge" => "left",
        "layers" => "1",
        "shape" => "straight",
        "waterlogged" | "powered" | "lit" | "open" | "extended" | "snowy" => "false",
        _ => values.first()?.as_str(),
    };
    values
        .iter()
        .find(|value| value.as_str() == preferred)
        .map(String::as_str)
}

const DENYLIST: &str = include_str!("../data/denylist.txt");

/// Mean linear color of a texture's first frame (animated textures are
/// vertical strips of squares); `None` when any pixel is not fully opaque.
fn mean_linear(png: &[u8]) -> Option<Vec3> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (width, height) = img.dimensions();
    if width == 0 {
        return None;
    }
    let rows = height.min(width);
    let mut sum = Vec3::ZERO;
    for y in 0..rows {
        for x in 0..width {
            let p = img.get_pixel(x, y).0;
            if p[3] != 255 {
                return None;
            }
            sum += Vec3::new(
                srgb8_to_linear(p[0]),
                srgb8_to_linear(p[1]),
                srgb8_to_linear(p[2]),
            );
        }
    }
    Some(sum / (width * rows) as f32)
}

fn block_color(
    layers: &mut Layers,
    name: &str,
    cache: &mut HashMap<String, Option<Vec3>>,
) -> Option<[u8; 3]> {
    let mut sum = Vec3::ZERO;
    for path in face_textures(layers, name)? {
        let mean = match cache.get(&path) {
            Some(cached) => *cached,
            None => {
                let mean = layers.read(&path).and_then(|bytes| mean_linear(&bytes));
                cache.insert(path, mean);
                mean
            }
        }?;
        sum += mean;
    }
    let mean = sum / 6.0;
    Some([
        linear_to_srgb8(mean.x),
        linear_to_srgb8(mean.y),
        linear_to_srgb8(mean.z),
    ])
}

struct JarColors {
    id: String,
    world_version: i64,
    colors: BTreeMap<String, [u8; 3]>,
}

/// Builds the color table from one or more client jars. Resource packs are
/// layered on top (a later pack beats an earlier one, and all beat the jar).
/// Colors come from the newest jar; `added` is the oldest jar that has the block.
pub fn build_table(
    jars: &[PathBuf],
    resource_packs: &[PathBuf],
    report: &dyn Report,
) -> Result<BlockTable> {
    if jars.is_empty() {
        return Err(err("at least one client jar is required"));
    }
    let denied: HashSet<String> = parse_palette_txt(DENYLIST).into_iter().collect();

    let mut found = Vec::new();
    for (i, jar) in jars.iter().enumerate() {
        report.progress(Stage::Load, i as u64, jars.len() as u64);
        let mut zip = open_zip(jar)?;
        let (id, world_version) =
            read_version(&mut zip).map_err(|m| err(format!("{}: {m}", jar.display())))?;
        let mut archives = Vec::new();
        for pack in resource_packs.iter().rev() {
            archives.push(open_zip(pack)?);
        }
        archives.push(zip);
        let layers = &mut Layers(archives);
        let mut cache = HashMap::new();
        let colors = layers
            .block_names()
            .into_iter()
            .filter(|name| !denied.contains(&format!("minecraft:{name}")))
            .filter_map(|name| {
                let rgb = block_color(layers, &name, &mut cache)?;
                Some((format!("minecraft:{name}"), rgb))
            })
            .collect();
        found.push(JarColors {
            id,
            world_version,
            colors,
        });
    }
    report.progress(Stage::Load, jars.len() as u64, jars.len() as u64);

    found.sort_by_key(|j| j.world_version);
    let newest = found.last().expect("at least one jar");
    let blocks = newest
        .colors
        .iter()
        .map(|(id, &rgb)| {
            let oldest = found
                .iter()
                .find(|j| j.colors.contains_key(id))
                .unwrap_or(newest);
            BlockColor {
                id: id.clone(),
                rgb,
                faces: None,
                opacity: None,
                added: oldest.id.clone(),
            }
        })
        .collect();
    Ok(BlockTable {
        format: 1,
        generated_from: found.iter().map(|j| j.id.clone()).collect(),
        blocks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::test_jar::*;
    use crate::color::{linear_to_srgb8, srgb8_to_linear};
    use crate::error::CanteraError;
    use crate::report::NoReport;
    use std::sync::Arc;

    fn measured_cube(z: &mut Zip, name: &str, png: Vec<u8>) {
        z.blockstate(
            name,
            &format!(r#"{{"variants":{{"":{{"model":"minecraft:block/{name}"}}}}}}"#),
        );
        z.file(&format!("assets/minecraft/models/block/{name}.json"), format!(r##"{{"textures":{{"all":"minecraft:block/{name}"}},"elements":[{{"from":[0,0,0],"to":[16,16,16],"faces":{{"down":{{"texture":"#all","cullface":"down"}},"up":{{"texture":"#all","cullface":"up"}},"north":{{"texture":"#all","cullface":"north"}},"south":{{"texture":"#all","cullface":"south"}},"west":{{"texture":"#all","cullface":"west"}},"east":{{"texture":"#all","cullface":"east"}}}}}}]}}"##).as_bytes());
        z.file(&format!("assets/minecraft/textures/block/{name}.png"), &png);
    }

    fn measured_top_side(z: &mut Zip, name: &str, top: Vec<u8>, side: Vec<u8>) {
        z.blockstate(
            name,
            &format!(r#"{{"variants":{{"":{{"model":"minecraft:block/{name}"}}}}}}"#),
        );
        z.file(&format!("assets/minecraft/models/block/{name}.json"), format!(r##"{{"textures":{{"top":"minecraft:block/{name}_top","bottom":"minecraft:block/{name}_top","side":"minecraft:block/{name}_side"}},"elements":[{{"from":[0,0,0],"to":[16,16,16],"faces":{{"down":{{"texture":"#bottom","cullface":"down"}},"up":{{"texture":"#top","cullface":"up"}},"north":{{"texture":"#side","cullface":"north"}},"south":{{"texture":"#side","cullface":"south"}},"west":{{"texture":"#side","cullface":"west"}},"east":{{"texture":"#side","cullface":"east"}}}}}}]}}"##).as_bytes());
        z.file(
            &format!("assets/minecraft/textures/block/{name}_top.png"),
            &top,
        );
        z.file(
            &format!("assets/minecraft/textures/block/{name}_side.png"),
            &side,
        );
    }

    #[test]
    fn measure_uniform_cube() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        measured_cube(&mut z, "stone", solid(2, 2, [100, 100, 100, 255]));
        let jar = z.finish(dir.path(), "stone.jar");
        let cache = crate::model::BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
        let result = measure(&cache, "minecraft:stone").unwrap();
        assert!(result.faces.iter().all(|c| *c == [100, 100, 100]));
        assert_eq!(result.mean, [100, 100, 100]);
        assert_eq!(result.opacity, 1.0);
    }

    #[test]
    fn measure_log_top_differs_from_side() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        measured_top_side(
            &mut z,
            "test_log",
            solid(2, 2, [200, 0, 0, 255]),
            solid(2, 2, [0, 0, 200, 255]),
        );
        let jar = z.finish(dir.path(), "log.jar");
        let cache = crate::model::BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
        let result = measure(&cache, "minecraft:test_log").unwrap();
        assert_ne!(result.faces[1], result.faces[2]);
    }

    #[test]
    fn tinted_leaves_use_default_foliage() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        z.blockstate(
            "oak_leaves",
            r#"{"variants":{"":{"model":"minecraft:block/oak_leaves"}}}"#,
        );
        let faces = ["down", "up", "north", "south", "west", "east"]
            .into_iter()
            .map(|face| {
                (
                    face.to_string(),
                    serde_json::json!({"texture":"#all", "tintindex":0}),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        let model = serde_json::json!({
            "textures": {"all":"minecraft:block/oak_leaves"},
            "elements": [{"from":[0,0,0],"to":[16,16,16],"faces":faces}]
        });
        z.file(
            "assets/minecraft/models/block/oak_leaves.json",
            model.to_string().as_bytes(),
        );
        z.file(
            "assets/minecraft/textures/block/oak_leaves.png",
            &solid(2, 2, [255, 255, 255, 255]),
        );
        let jar = z.finish(dir.path(), "leaves.jar");
        let cache = crate::model::BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
        let result = measure(&cache, "minecraft:oak_leaves").unwrap();
        assert!(result
            .faces
            .iter()
            .all(|color| *color == [0x48, 0xb5, 0x18]));
    }

    #[test]
    fn measure_skips_non_cube() {
        let dir = tempfile::tempdir().unwrap();
        let jar = fake_jar(dir.path());
        let cache = crate::model::BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
        assert!(measure(&cache, "minecraft:oak_stairs").is_none());
    }

    #[test]
    fn opacity_of_half_alpha_texture_is_half() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        measured_cube(&mut z, "half", solid(2, 2, [90, 100, 110, 128]));
        let jar = z.finish(dir.path(), "half.jar");
        let cache = crate::model::BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
        let result = measure(&cache, "minecraft:half").unwrap();
        assert!((result.opacity - 128.0 / 255.0).abs() < 0.01);
    }

    #[test]
    fn default_leaf_tint_matches_foliage_colormap() {
        assert_eq!(default_tint("minecraft:oak_leaves"), [0x48, 0xb5, 0x18]);
        assert_eq!(default_tint("minecraft:grass_block"), [0x7c, 0xbd, 0x6b]);
        assert_eq!(default_tint("minecraft:water"), [0x3f, 0x76, 0xe4]);
    }

    #[test]
    fn blocks_json_roundtrip_unchanged() {
        let table = BlockTable::bundled().unwrap();
        let source = include_str!("../data/blocks.json").replace("\r\n", "\n");
        assert_eq!(table.to_json().unwrap(), source);
    }

    #[test]
    fn client_block_enters_all_palette_with_version_filter() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = Zip::new();
        old.version("1.20", 3463);
        measured_cube(&mut old, "stone", solid(2, 2, [110, 110, 110, 255]));
        let old_jar = old.finish(dir.path(), "old.jar");
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        measured_cube(&mut z, "stone", solid(2, 2, [110, 110, 110, 255]));
        measured_cube(&mut z, "future_cube", solid(2, 2, [30, 90, 140, 255]));
        let jar = z.finish(dir.path(), "client.jar");
        let catalog =
            crate::catalog::BlockCatalog::from_client(&[old_jar, jar], &[], &NoReport).unwrap();
        let table = table_from_catalog(&catalog);
        assert!(table.get("minecraft:future_cube").unwrap().faces.is_some());
        let filtered = crate::blocks::build_palette(
            &table,
            &crate::blocks::PaletteSource::Preset("all".into()),
            crate::version::find("1.20.4").unwrap(),
            &NoReport,
        )
        .unwrap();
        assert!(!filtered
            .blocks
            .iter()
            .any(|b| b.id == "minecraft:future_cube"));
    }

    fn ids(t: &BlockTable) -> Vec<&str> {
        t.blocks.iter().map(|b| b.id.as_str()).collect()
    }

    fn rgb(t: &BlockTable, id: &str) -> [u8; 3] {
        t.get(id).unwrap_or_else(|| panic!("{id} missing")).rgb
    }

    #[test]
    fn fake_jar_table() {
        let dir = tempfile::tempdir().unwrap();
        let t = build_table(&[fake_jar(dir.path())], &[], &NoReport).unwrap();
        assert_eq!(
            ids(&t),
            [
                "minecraft:lava_like",
                "minecraft:oak_log",
                "minecraft:stone"
            ]
        );
        assert_eq!(rgb(&t, "minecraft:stone"), [100, 100, 100]);
        assert_eq!(rgb(&t, "minecraft:lava_like"), [10, 10, 10]);
        let lin = srgb8_to_linear(200);
        assert_eq!(
            rgb(&t, "minecraft:oak_log"),
            [
                linear_to_srgb8(2.0 * lin / 6.0),
                0,
                linear_to_srgb8(4.0 * lin / 6.0)
            ]
        );
        assert!(t.blocks.iter().all(|b| b.added == "1.21.4"));
        assert_eq!(t.generated_from, ["1.21.4"]);
        assert_eq!(t.format, 1);
    }

    #[test]
    fn two_jars_added_is_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Zip::new();
        a.version("1.20", 3463);
        a.cube_all("stone", solid(2, 2, [90, 90, 90, 255]));
        let a = a.finish(dir.path(), "a.jar");
        let mut b = Zip::new();
        b.version("1.21.4", 4189);
        b.cube_all("stone", solid(2, 2, [100, 100, 100, 255]));
        b.oak_log();
        let b = b.finish(dir.path(), "b.jar");

        // Order on the command line must not matter.
        for jars in [[a.clone(), b.clone()], [b, a]] {
            let t = build_table(&jars, &[], &NoReport).unwrap();
            assert_eq!(t.get("minecraft:stone").unwrap().added, "1.20");
            assert_eq!(t.get("minecraft:oak_log").unwrap().added, "1.21.4");
            // Colors come from the newest jar.
            assert_eq!(rgb(&t, "minecraft:stone"), [100, 100, 100]);
            assert_eq!(t.generated_from, ["1.20", "1.21.4"]);
        }
    }

    #[test]
    fn blocks_missing_from_the_newest_jar_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Zip::new();
        a.version("1.20", 3463);
        a.cube_all("stone", solid(2, 2, [90, 90, 90, 255]));
        a.cube_all("removed_block", solid(2, 2, [1, 2, 3, 255]));
        let a = a.finish(dir.path(), "a.jar");
        let mut b = Zip::new();
        b.version("1.21.4", 4189);
        b.cube_all("stone", solid(2, 2, [100, 100, 100, 255]));
        let b = b.finish(dir.path(), "b.jar");
        let t = build_table(&[a, b], &[], &NoReport).unwrap();
        assert_eq!(ids(&t), ["minecraft:stone"]);
    }

    #[test]
    fn resource_pack_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let jar = fake_jar(dir.path());
        let mut pack = Zip::new();
        pack.file(
            "assets/minecraft/textures/block/stone.png",
            &solid(2, 2, [50, 50, 50, 255]),
        );
        let pack = pack.finish(dir.path(), "pack.zip");
        let t = build_table(&[jar], &[pack], &NoReport).unwrap();
        assert_eq!(rgb(&t, "minecraft:stone"), [50, 50, 50]);
    }

    #[test]
    fn later_resource_pack_wins() {
        let dir = tempfile::tempdir().unwrap();
        let jar = fake_jar(dir.path());
        let mut first = Zip::new();
        first.file(
            "assets/minecraft/textures/block/stone.png",
            &solid(2, 2, [50, 50, 50, 255]),
        );
        let first = first.finish(dir.path(), "first.zip");
        let mut second = Zip::new();
        second.file(
            "assets/minecraft/textures/block/stone.png",
            &solid(2, 2, [60, 60, 60, 255]),
        );
        let second = second.finish(dir.path(), "second.zip");
        let t = build_table(&[jar], &[first, second], &NoReport).unwrap();
        assert_eq!(rgb(&t, "minecraft:stone"), [60, 60, 60]);
    }

    #[test]
    fn resource_pack_can_add_a_block_model() {
        let dir = tempfile::tempdir().unwrap();
        let jar = fake_jar(dir.path());
        let mut pack = Zip::new();
        pack.cube_all("ruby_block", solid(2, 2, [150, 10, 20, 255]));
        let pack = pack.finish(dir.path(), "pack.zip");
        let t = build_table(&[jar], &[pack], &NoReport).unwrap();
        assert_eq!(rgb(&t, "minecraft:ruby_block"), [150, 10, 20]);
    }

    #[test]
    fn unsupported_blockstates_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        z.cube_all("stone", solid(2, 2, [100, 100, 100, 255]));
        z.file(
            "assets/minecraft/blockstates/fence.json",
            br#"{"multipart":[{"apply":{"model":"minecraft:block/stone"}}]}"#,
        );
        z.file(
            "assets/minecraft/blockstates/grass.json",
            br#"{"variants":{"snowy=false":{"model":"minecraft:block/stone"},"snowy=true":{"model":"minecraft:block/stone"}}}"#,
        );
        z.file("assets/minecraft/blockstates/broken.json", b"{ not json");
        let t = build_table(&[z.finish(dir.path(), "j.jar")], &[], &NoReport).unwrap();
        assert_eq!(ids(&t), ["minecraft:stone"]);
    }

    #[test]
    fn variant_arrays_and_texture_aliases_resolve() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        z.file(
            "assets/minecraft/blockstates/dirt.json",
            br##"{"variants":{"":[{"model":"minecraft:block/dirt"},{"model":"minecraft:block/dirt","y":90}]}}"##,
        );
        z.file(
            "assets/minecraft/models/block/dirt.json",
            br##"{"parent":"minecraft:block/cube_bottom_top","textures":{"particle":"#side","top":"#side","bottom":"#side","side":"minecraft:block/dirt"}}"##,
        );
        z.file(
            "assets/minecraft/textures/block/dirt.png",
            &solid(2, 2, [134, 96, 67, 255]),
        );
        let t = build_table(&[z.finish(dir.path(), "j.jar")], &[], &NoReport).unwrap();
        assert_eq!(rgb(&t, "minecraft:dirt"), [134, 96, 67]);
    }

    #[test]
    fn child_model_overrides_parent_textures() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.version("1.21.4", 4189);
        z.file(
            "assets/minecraft/blockstates/b.json",
            br#"{"variants":{"":{"model":"minecraft:block/b"}}}"#,
        );
        z.file(
            "assets/minecraft/models/block/b.json",
            br#"{"parent":"minecraft:block/base","textures":{"all":"minecraft:block/child"}}"#,
        );
        z.file(
            "assets/minecraft/models/block/base.json",
            br#"{"parent":"minecraft:block/cube_all","textures":{"all":"minecraft:block/parent"}}"#,
        );
        z.file(
            "assets/minecraft/textures/block/child.png",
            &solid(2, 2, [11, 22, 33, 255]),
        );
        z.file(
            "assets/minecraft/textures/block/parent.png",
            &solid(2, 2, [99, 99, 99, 255]),
        );
        let t = build_table(&[z.finish(dir.path(), "j.jar")], &[], &NoReport).unwrap();
        assert_eq!(rgb(&t, "minecraft:b"), [11, 22, 33]);
    }

    #[test]
    fn missing_version_json_is_a_color_table_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut z = Zip::new();
        z.cube_all("stone", solid(2, 2, [1, 1, 1, 255]));
        let jar = z.finish(dir.path(), "j.jar");
        assert!(matches!(
            build_table(&[jar], &[], &NoReport),
            Err(CanteraError::ColorTable(_))
        ));
    }

    #[test]
    fn unreadable_inputs_are_color_table_errors() {
        let dir = tempfile::tempdir().unwrap();
        let not_zip = dir.path().join("x.jar");
        std::fs::write(&not_zip, b"definitely not a zip").unwrap();
        assert!(matches!(
            build_table(&[not_zip], &[], &NoReport),
            Err(CanteraError::ColorTable(_))
        ));
        let missing = dir.path().join("missing.jar");
        assert!(matches!(
            build_table(&[missing], &[], &NoReport),
            Err(CanteraError::ColorTable(_))
        ));
        assert!(matches!(
            build_table(&[], &[], &NoReport),
            Err(CanteraError::ColorTable(_))
        ));
    }

    #[test]
    fn denylist_covers_technical_blocks() {
        let denied = parse_palette_txt(DENYLIST);
        for id in [
            "barrier",
            "structure_block",
            "test_instance_block",
            "tnt",
            "sand",
        ] {
            assert!(denied.contains(&format!("minecraft:{id}")), "{id}");
        }
    }

    #[test]
    fn table_roundtrips_through_json() {
        let dir = tempfile::tempdir().unwrap();
        let t = build_table(&[fake_jar(dir.path())], &[], &NoReport).unwrap();
        let json = t.to_json().unwrap();
        assert_eq!(BlockTable::from_json(&json).unwrap(), t);
        assert_eq!(json.lines().filter(|l| l.contains("\"id\"")).count(), 3);
    }
}

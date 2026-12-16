use cantera_core::{
    catalog::BlockCatalog,
    model::{mesh_fluid, BakedCache, Fluid, RenderLayer},
    NoReport,
};
use std::{collections::BTreeSet, env, path::PathBuf, sync::Arc, time::Instant};

fn catalog() -> (BlockCatalog, BakedCache) {
    let jar = PathBuf::from(env::var_os("CANTERA_TEST_JAR").expect("set CANTERA_TEST_JAR"));
    let catalog = BlockCatalog::from_client(std::slice::from_ref(&jar), &[], &NoReport).unwrap();
    let cache = BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
    (catalog, cache)
}

fn states(info: &cantera_core::registry::BlockInfo) -> Vec<String> {
    let props: Vec<_> = info
        .properties
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let total = props
        .iter()
        .fold(1usize, |n, (_, v)| n.saturating_mul(v.len()));
    let stride = total.div_ceil(4096).max(1);
    // Enumerate at most 4096 combinations with a stable mixed-radix stride.
    fn walk(
        props: &[(String, Vec<String>)],
        at: usize,
        current: &mut Vec<(String, String)>,
        index: &mut usize,
        stride: usize,
        out: &mut Vec<Vec<(String, String)>>,
    ) {
        if at == props.len() {
            if (*index).is_multiple_of(stride) {
                out.push(current.clone());
            }
            *index += 1;
            return;
        }
        for value in &props[at].1 {
            current.push((props[at].0.clone(), value.clone()));
            walk(props, at + 1, current, index, stride, out);
            current.pop();
        }
    }
    let mut combos = Vec::new();
    let mut index = 0;
    walk(&props, 0, &mut Vec::new(), &mut index, stride, &mut combos);
    combos
        .into_iter()
        .map(|pairs| {
            if pairs.is_empty() {
                info.id.clone()
            } else {
                format!(
                    "{}[{}]",
                    info.id,
                    pairs
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            }
        })
        .collect()
}

#[test]
#[ignore]
fn every_state_bakes() {
    let (catalog, cache) = catalog();
    let mut builtin = BTreeSet::new();
    for block in catalog.blocks() {
        for state in states(&block.info) {
            let is_builtin = cache.is_entity_rendered(&state);
            if is_builtin {
                builtin.insert(block.info.id.clone());
            }
            let baked = cache.get(&state, 0);
            assert!(
                baked
                    .quads
                    .iter()
                    .all(|q| q.texture.as_ref() != "cantera:flat")
                    || is_builtin,
                "fallback for {state}"
            );
        }
    }
    println!("builtin blocks: {}", builtin.len());
    for id in builtin {
        println!("{id}");
    }
}

#[test]
#[ignore]
fn no_known_non_cube_drawn_as_cube() {
    let (catalog, cache) = catalog();
    let groups = [
        "stairs",
        "slab",
        "fence",
        "wall",
        "pane",
        "door",
        "trapdoor",
        "torch",
        "button",
        "pressure_plate",
        "carpet",
        "flower",
        "tulip",
        "sapling",
        "lantern",
    ];
    for block in catalog.blocks() {
        let name = block
            .info
            .id
            .strip_prefix("minecraft:")
            .unwrap_or(&block.info.id);
        if groups.iter().any(|g| name.contains(g))
            && !name.starts_with("flowering_")
            && !name.ends_with("_slab")
            && !name.ends_with("_wall_banner")
            && !name.ends_with("_head")
            && !name.ends_with("_skull")
            && !name.contains("jack_o_lantern")
            && !name.ends_with("_sea_lantern")
            && name != "sea_lantern"
            && !name.ends_with("_sea_lantern")
        {
            for state in states(&block.info) {
                assert!(!cache.get(&state, 0).full_cube, "{state} baked as a cube");
            }
        }
    }
}

#[test]
#[ignore]
fn every_texture_resolves() {
    let (catalog, cache) = catalog();
    let jar = PathBuf::from(env::var_os("CANTERA_TEST_JAR").unwrap());
    let file = std::fs::File::open(jar).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut entity_textures = BTreeSet::new();
    for block in catalog.blocks() {
        for state in states(&block.info) {
            let baked = cache.get(&state, 0);
            if cache.is_entity_rendered(&state) {
                entity_textures.extend(baked.quads.iter().map(|q| q.texture.to_string()));
            }
        }
    }
    for texture in cache.textures() {
        if texture.as_ref() == "cantera:flat" || entity_textures.contains(texture.as_ref()) {
            continue;
        }
        let (namespace, path) = texture.split_once(':').unwrap_or(("minecraft", &texture));
        let entry = format!("assets/{namespace}/textures/{path}.png");
        assert!(archive.by_name(&entry).is_ok(), "missing texture {entry}");
    }
}

#[test]
#[ignore]
fn bake_all_under_budget() {
    let (catalog, cache) = catalog();
    let start = Instant::now();
    for block in catalog.blocks() {
        for state in states(&block.info) {
            cache.get(&state, 0);
        }
    }
    let elapsed = start.elapsed();
    println!("bake all states: {elapsed:.3?}");
    assert!(elapsed.as_secs_f64() < 1.85, "baking took {elapsed:.3?}");
}

#[test]
#[ignore]
fn every_translucent_block_classified() {
    let Some(jar) = env::var_os("CANTERA_TEST_JAR").map(PathBuf::from) else {
        println!("skipped: CANTERA_TEST_JAR is not set");
        return;
    };
    if !jar.is_file() {
        println!("skipped: {} does not exist", jar.display());
        return;
    }
    let cache = BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
    let mut expected = [
        "water",
        "ice",
        "slime_block",
        "honey_block",
        "nether_portal[axis=x]",
    ]
    .map(str::to_owned)
    .to_vec();
    const COLORS: [&str; 16] = [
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
    for color in COLORS {
        expected.push(format!("{color}_stained_glass"));
        expected.push(format!("{color}_stained_glass_pane"));
    }
    for block in expected {
        let translucent = if block == "water" {
            let quads = mesh_fluid(Fluid::Water, 0, |_| None);
            !quads.is_empty() && quads.iter().all(|q| q.layer == RenderLayer::Translucent)
        } else {
            cache
                .get(&block, 0)
                .quads
                .iter()
                .any(|q| q.layer == RenderLayer::Translucent)
        };
        assert!(translucent, "{block} was not classified Translucent");
        println!("{block}: Translucent");
    }
    let tinted = cache.get("tinted_glass", 0);
    let layers: Vec<_> = tinted.quads.iter().map(|q| q.layer).collect();
    assert!(
        layers.contains(&RenderLayer::Translucent) || layers.contains(&RenderLayer::Cutout),
        "tinted_glass had no quads to classify"
    );
    println!("tinted_glass: {layers:?} (either Translucent or Cutout accepted)");
}

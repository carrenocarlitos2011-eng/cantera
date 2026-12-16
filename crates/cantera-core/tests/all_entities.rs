use cantera_core::{
    catalog::BlockCatalog,
    entity_model::{entity_kind, EntityData},
    model::BakedCache,
    NoReport,
};
use fastnbt::Value;
use std::{collections::BTreeSet, env, path::PathBuf, sync::Arc};

fn setup() -> Option<(BlockCatalog, BakedCache)> {
    let jar = PathBuf::from(env::var_os("CANTERA_TEST_JAR")?);
    let catalog = BlockCatalog::from_client(std::slice::from_ref(&jar), &[], &NoReport).unwrap();
    let cache = BakedCache::new(&[jar], &[], Arc::new(NoReport)).unwrap();
    Some((catalog, cache))
}

#[test]
#[ignore]
fn entity_blocks_without_rust_model() {
    let Some((catalog, cache)) = setup() else {
        eprintln!("CANTERA_TEST_JAR is not set; skipping real-jar check");
        return;
    };
    let generic: Vec<_> = catalog
        .blocks()
        .iter()
        .filter(|block| cache.is_entity_rendered(&block.info.id))
        .filter(|block| entity_kind(&block.info.id).is_none())
        .map(|block| {
            let model = cache.get_entity(&block.info.id, &EntityData::default());
            assert!(
                !model.quads.is_empty(),
                "generic fallback produced no quads for {}",
                block.info.id
            );
            block.info.id.clone()
        })
        .collect();
    println!(
        "blocks using generic entity fallback ({}): {generic:#?}",
        generic.len()
    );

    // Known entity blocks must also survive the generic/model-specific bake.
    for block in catalog.blocks() {
        if entity_kind(&block.info.id).is_some() {
            let model = cache.get_entity(&block.info.id, &EntityData::default());
            assert!(
                !model.quads.is_empty(),
                "empty entity model: {}",
                block.info.id
            );
        }
    }
}

#[test]
#[ignore]
fn every_entity_texture_resolves() {
    let Some((catalog, cache)) = setup() else {
        eprintln!("CANTERA_TEST_JAR is not set; skipping real-jar check");
        return;
    };
    let mut missing = BTreeSet::new();
    for block in catalog.blocks() {
        if entity_kind(&block.info.id).is_none() {
            continue;
        }
        let baked = cache.get_entity(&block.info.id, &EntityData::default());
        for quad in &baked.quads {
            if quad.texture.as_ref() != "cantera:flat"
                && !quad.texture.starts_with("cantera:dyn/")
                && cache.texture_image(&quad.texture).is_none()
            {
                missing.insert(quad.texture.to_string());
            }
        }
    }
    assert!(
        missing.is_empty(),
        "unresolved entity textures: {missing:#?}"
    );
}

fn compound(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Compound(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect(),
    )
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

#[test]
#[ignore]
fn sample_nbt_bakes() {
    let Some((_, cache)) = setup() else {
        eprintln!("CANTERA_TEST_JAR is not set; skipping real-jar check");
        return;
    };
    let text = compound([
        (
            "messages",
            Value::List(vec![string("{\"text\":\"Cantera\"}")]),
        ),
        ("color", string("black")),
    ]);
    let sign_nbt = compound([("front_text", text)]);
    let banner_nbt = compound([(
        "patterns",
        Value::List(
            [
                "stripe_bottom",
                "stripe_top",
                "stripe_left",
                "stripe_right",
                "cross",
                "circle",
            ]
            .into_iter()
            .map(|pattern| compound([("pattern", string(pattern)), ("color", string("red"))]))
            .collect(),
        ),
    )]);
    let skull_nbt = compound([("profile", string("CanteraTest"))]);
    let pot_nbt = compound([(
        "sherds",
        Value::List(
            [
                "brick",
                "angler_pottery_sherd",
                "archer_pottery_sherd",
                "prize_pottery_sherd",
            ]
            .into_iter()
            .map(string)
            .collect(),
        ),
    )]);
    let chest_nbt = compound([]);

    let samples = [
        ("minecraft:oak_sign[rotation=0]", sign_nbt),
        ("minecraft:white_banner[rotation=0]", banner_nbt),
        ("minecraft:player_head[rotation=0]", skull_nbt),
        ("minecraft:decorated_pot", pot_nbt),
        ("minecraft:chest[facing=north,type=single]", chest_nbt),
    ];
    for (state, nbt) in samples {
        let data = EntityData::from_nbt(&nbt, 4325);
        let baked = cache.get_entity(state, &data);
        assert!(!baked.quads.is_empty(), "no baked quads for {state}");
    }
}

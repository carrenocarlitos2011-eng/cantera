#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_examples() {
        let cases = [
            ("water", Family::Fluids),
            ("lava", Family::Fluids),
            ("oak_sign", Family::Entities),
            ("skeleton_skull", Family::Entities),
            ("chest", Family::Entities),
            ("white_bed", Family::Entities),
            ("redstone_wire", Family::Redstone),
            ("repeater", Family::Redstone),
            ("sticky_piston", Family::Redstone),
            ("stone_button", Family::Redstone),
            ("oak_pressure_plate", Family::Redstone),
            ("lever", Family::Redstone),
            ("hopper", Family::Redstone),
            ("rail", Family::Redstone),
            ("observer", Family::Redstone),
            ("white_wool", Family::Colored),
            ("light_blue_concrete", Family::Colored),
            ("magenta_stained_glass", Family::Colored),
            ("oak_planks", Family::Wood),
            ("spruce_log", Family::Wood),
            ("cherry_slab", Family::Wood),
            ("mangrove_door", Family::Wood),
            ("oak_leaves", Family::Wood),
            ("birch_sapling", Family::Wood),
            ("dandelion", Family::Plants),
            ("wheat", Family::Plants),
            ("vine", Family::Plants),
            ("moss_block", Family::Plants),
            ("stone", Family::Stone),
            ("deepslate", Family::Stone),
            ("granite", Family::Stone),
            ("tuff", Family::Stone),
            ("bricks", Family::Stone),
            ("blackstone", Family::Stone),
            ("basalt", Family::Stone),
            ("sandstone", Family::Stone),
            ("prismarine", Family::Stone),
            ("end_stone", Family::Stone),
            ("lantern", Family::Decoration),
            ("glass_pane", Family::Decoration),
            ("iron_bars", Family::Decoration),
        ];
        for (id, expected) in cases {
            assert_eq!(family(id), expected, "{id}");
        }
    }

    #[test]
    fn every_bundled_block_has_family_and_other_is_small() {
        let catalog = crate::catalog::BlockCatalog::bundled();
        let other = catalog
            .blocks()
            .iter()
            .filter(|b| family(&b.info.id) == Family::Other)
            .count();
        assert!(
            other * 10 < catalog.blocks().len(),
            "{other} of {} blocks classified Other: {}",
            catalog.blocks().len(),
            catalog
                .blocks()
                .iter()
                .filter(|b| family(&b.info.id) == Family::Other)
                .map(|b| b.info.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
}
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// Broad block categories used by the picker and catalog search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Stone,
    Wood,
    Plants,
    Redstone,
    Decoration,
    Entities,
    Fluids,
    Colored,
    Other,
}

/// Classify a block id using its name and, for crossed plants, its shape.
pub fn family(id: &str) -> Family {
    let id = crate::blockstate::base_id(id);
    let name = id.strip_prefix("minecraft:").unwrap_or(id);

    if matches!(name, "water" | "lava" | "bubble_column") {
        return Family::Fluids;
    }
    if name.ends_with("_sign")
        || name.ends_with("_banner")
        || name.ends_with("_head")
        || name.ends_with("_skull")
        || name == "chest"
        || name.ends_with("_chest")
        || name.ends_with("shulker_box")
        || name.ends_with("_bed")
    {
        return Family::Entities;
    }
    if name.starts_with("redstone")
        || matches!(
            name,
            "repeater"
                | "comparator"
                | "observer"
                | "lever"
                | "hopper"
                | "dropper"
                | "dispenser"
                | "rail"
                | "target"
                | "daylight_detector"
                | "sculk_sensor"
                | "crafter"
        )
        || name.starts_with("piston")
        || name.ends_with("_piston")
        || name.ends_with("_button")
        || name.ends_with("_pressure_plate")
        || name.ends_with("_rail")
        || name.starts_with("tripwire")
    {
        return Family::Redstone;
    }
    if has_color_prefix(name) {
        return Family::Colored;
    }
    if is_wood_block(name) {
        return Family::Wood;
    }
    if matches!(crate::shape::shape_of(id), crate::shape::Shape::Cross)
        || name.ends_with("_leaves")
        || name.ends_with("_sapling")
        || name.ends_with("_flower")
        || [
            "coral", "bush", "stem", "azalea", "cactus", "mushroom", "vine", "dripleaf", "grass",
            "root", "lichen", "kelp", "seagrass", "flower", "wart", "crop", "fern", "petal",
            "lily", "pickle", "cocoa", "wheat", "carrot", "potato", "beetroot",
        ]
        .iter()
        .any(|part| name.contains(part))
        || is_plant_name(name)
    {
        return Family::Plants;
    }
    if [
        "stone",
        "deepslate",
        "granite",
        "diorite",
        "andesite",
        "tuff",
        "brick",
        "blackstone",
        "basalt",
        "sandstone",
        "prismarine",
        "end_stone",
        "purpur",
        "quartz",
        "amethyst",
        "debris",
        "bedrock",
        "calcite",
        "clay",
        "coal",
        "copper_block",
        "copper_ore",
        "raw_copper",
        "cut_copper",
        "waxed_copper",
        "diamond_block",
        "diamond_ore",
        "dirt",
        "emerald_block",
        "emerald_ore",
        "gold_block",
        "gold_ore",
        "raw_gold",
        "gravel",
        "ice",
        "iron_block",
        "iron_ore",
        "raw_iron",
        "lapis_block",
        "lapis_ore",
        "netherite",
        "obsidian",
        "_ore",
        "raw_",
        "mud",
        "sand",
        "sponge",
        "sulfur",
        "cinnabar",
        "resin",
    ]
    .iter()
    .any(|part| name.contains(part))
        || name.ends_with("_ore")
        || name.starts_with("cobble")
    {
        return Family::Stone;
    }
    if [
        "lantern",
        "torch",
        "candle",
        "pot",
        "carpet",
        "glass",
        "pane",
        "chain",
        "bars",
        "barrel",
        "beacon",
        "bell",
        "bookshelf",
        "furnace",
        "table",
        "anvil",
        "cauldron",
        "campfire",
        "copper_golem_statue",
        "jukebox",
        "lectern",
        "scaffolding",
        "shulker_box",
        "spawner",
        "tnt",
        "end_rod",
        "lightning_rod",
        "ladder",
        "frame",
        "conduit",
        "composter",
        "cake",
        "pumpkin",
        "melon",
        "hay",
        "bone_block",
        "honey",
        "soul_",
        "froglight",
        "frosted_ice",
        "snow",
        "fire",
        "portal",
        "structure_",
        "command_block",
        "barrier",
        "air",
        "anchor",
        "egg",
        "door",
        "trapdoor",
        "slab",
        "stairs",
        "wall",
        "fence",
        "gate",
        "sign",
        "banner",
        "head",
        "skull",
        "bed",
    ]
    .iter()
    .any(|part| name.contains(part))
    {
        return Family::Decoration;
    }
    Family::Other
}

fn has_color_prefix(name: &str) -> bool {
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
    COLORS.iter().any(|color| {
        name.strip_prefix(color)
            .is_some_and(|tail| tail.starts_with('_'))
    })
}

fn is_wood_block(name: &str) -> bool {
    static WOODS: OnceLock<BTreeSet<String>> = OnceLock::new();
    let woods = WOODS.get_or_init(|| {
        crate::registry::BlockRegistry::bundled()
            .blocks
            .iter()
            .filter_map(|block| {
                block
                    .id
                    .strip_prefix("minecraft:")?
                    .strip_suffix("_planks")
                    .map(str::to_owned)
            })
            .collect()
    });
    let tokens: Vec<_> = name.split('_').collect();
    woods.iter().any(|wood| {
        let wood_tokens: Vec<_> = wood.split('_').collect();
        tokens
            .windows(wood_tokens.len())
            .any(|window| window == wood_tokens)
    })
}

fn is_plant_name(name: &str) -> bool {
    name == "vine"
        || name == "kelp"
        || name.starts_with("moss")
        || name.ends_with("_flower")
        || name.ends_with("_crop")
        || matches!(
            name,
            "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "nether_wart"
                | "cocoa"
                | "pumpkin_stem"
                | "melon_stem"
                | "lily_pad"
                | "glow_lichen"
        )
}

//! Bedrock `.mcstructure` export: little-endian NBT that the Bedrock
//! structure block loads. Only blocks with a known Bedrock twin are
//! written; the rest are left as air and reported, never given an invented id.

use crate::block::BlockId;
use crate::geom::IBox;
use crate::world::World;
use cantera_core::blockstate::{base_id, properties};
use cantera_core::{CanteraError, Report, Result, Warning};
use glam::IVec3;
use rustc_hash::FxHashMap;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Table {
    same: Vec<String>,
    renamed: BTreeMap<String, String>,
    wood: Vec<String>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_str(include_str!("../../cantera-core/data/bedrock_blocks.json"))
            .expect("bedrock_blocks.json is valid")
    })
}

/// Block state value in a Bedrock palette entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    Byte(i8),
    Int(i32),
    Str(String),
}

/// A Bedrock block: `minecraft:` name plus its states.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Bedrock {
    pub name: String,
    pub states: Vec<(String, State)>,
}

fn plain(name: &str) -> Bedrock {
    Bedrock {
        name: format!("minecraft:{name}"),
        states: Vec::new(),
    }
}

const STONE_SHAPES: &[&str] = &[
    "stone",
    "cobblestone",
    "mossy_cobblestone",
    "stone_brick",
    "mossy_stone_brick",
    "brick",
    "sandstone",
    "smooth_sandstone",
    "cut_sandstone",
    "red_sandstone",
    "smooth_red_sandstone",
    "cut_red_sandstone",
    "prismarine",
    "prismarine_brick",
    "dark_prismarine",
    "nether_brick",
    "red_nether_brick",
    "blackstone",
    "polished_blackstone_brick",
    "end_stone_brick",
    "purpur",
    "quartz",
    "cobbled_deepslate",
    "polished_deepslate",
    "deepslate_brick",
    "deepslate_tile",
    "mud_brick",
    "granite",
    "polished_granite",
    "diorite",
    "polished_diorite",
    "andesite",
    "polished_andesite",
    "tuff",
    "copper",
    "cut_copper",
    "exposed_cut_copper",
    "weathered_cut_copper",
    "oxidized_cut_copper",
];

/// The Bedrock block for a Java block (id with states), if there is one.
pub fn to_bedrock(java: &str) -> Option<Bedrock> {
    let t = table();
    let base = base_id(java);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    if short == "air" || short == "cave_air" || short == "void_air" {
        return Some(plain("air"));
    }
    let props = properties(java);
    let prop = |k: &str| props.get(k).map(String::as_str);
    if short.ends_with("_door") {
        let direction = match prop("facing")? {
            "east" => 0,
            "south" => 1,
            "west" => 2,
            "north" => 3,
            _ => return None,
        };
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![
                ("direction".into(), State::Int(direction)),
                (
                    "upper_block_bit".into(),
                    State::Byte(i8::from(prop("half") == Some("upper"))),
                ),
                (
                    "open_bit".into(),
                    State::Byte(i8::from(prop("open") == Some("true"))),
                ),
                (
                    "door_hinge_bit".into(),
                    State::Byte(i8::from(prop("hinge") == Some("right"))),
                ),
            ],
        });
    }
    if short.ends_with("_trapdoor") {
        let direction = match prop("facing")? {
            "north" => 0,
            "south" => 1,
            "west" => 2,
            "east" => 3,
            _ => return None,
        };
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![
                ("direction".into(), State::Int(direction)),
                (
                    "open_bit".into(),
                    State::Byte(i8::from(prop("open") == Some("true"))),
                ),
                (
                    "upside_down_bit".into(),
                    State::Byte(i8::from(prop("half") == Some("top"))),
                ),
            ],
        });
    }
    if short == "torch"
        || short == "soul_torch"
        || short == "wall_torch"
        || short == "soul_wall_torch"
        || short == "redstone_wall_torch"
    {
        let facing = if short.contains("wall_torch") {
            prop("facing")?
        } else {
            "top"
        };
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![("torch_facing_direction".into(), State::Str(facing.into()))],
        });
    }
    if short == "lantern" || short == "soul_lantern" {
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![(
                "hanging".into(),
                State::Byte(i8::from(prop("hanging") == Some("true"))),
            )],
        });
    }
    if short.ends_with("_leaves") {
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![(
                "persistent_bit".into(),
                State::Byte(i8::from(prop("persistent") == Some("true"))),
            )],
        });
    }
    // Bedrock uses these names directly; Java's four wall connections map to
    // Bedrock's wall_connection_type_* strings. Missing properties are left at
    // the Bedrock default instead of guessing a connection.
    if short.ends_with("_wall") || short == "cobblestone_wall" {
        let mut states = Vec::new();
        for (java, bedrock) in [
            ("north", "north"),
            ("east", "east"),
            ("south", "south"),
            ("west", "west"),
        ] {
            if let Some(value) = prop(java) {
                let value = match value {
                    "none" => "none",
                    "low" => "short",
                    "tall" => "tall",
                    _ => continue,
                };
                states.push((
                    format!("wall_connection_type_{bedrock}"),
                    State::Str(value.into()),
                ));
            }
        }
        if let Some(v) = prop("up") {
            states.push(("wall_post_bit".into(), State::Byte(i8::from(v == "true"))));
        }
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states,
        });
    }
    if short.ends_with("_fence_gate") {
        let direction = match prop("facing")? {
            "south" => 0,
            "west" => 1,
            "north" => 2,
            "east" => 3,
            _ => return None,
        };
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![
                ("direction".into(), State::Int(direction)),
                (
                    "open_bit".into(),
                    State::Byte(i8::from(prop("open") == Some("true"))),
                ),
                (
                    "in_wall_bit".into(),
                    State::Byte(i8::from(prop("in_wall") == Some("true"))),
                ),
            ],
        });
    }
    if short == "water" || short == "lava" {
        // Java flow levels 8..15 represent falling fluid; Bedrock uses the
        // same liquid_depth range. A missing level is a source (depth zero).
        let level = prop("level")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0);
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![("liquid_depth".into(), State::Int(level))],
        });
    }
    if [
        "chest",
        "trapped_chest",
        "barrel",
        "furnace",
        "smoker",
        "blast_furnace",
        "dispenser",
        "dropper",
    ]
    .contains(&short)
    {
        let facing = prop("facing").unwrap_or("north");
        let (key, val) = if matches!(short, "chest" | "trapped_chest" | "barrel") {
            (
                "facing_direction",
                match facing {
                    "down" => 0,
                    "up" => 1,
                    "north" => 2,
                    "south" => 3,
                    "west" => 4,
                    "east" => 5,
                    _ => return None,
                },
            )
        } else {
            (
                "minecraft:cardinal_direction",
                match facing {
                    "north" => 0,
                    "south" => 1,
                    "west" => 2,
                    "east" => 3,
                    _ => return None,
                },
            )
        };
        let state = if key == "minecraft:cardinal_direction" {
            let direction = match val {
                0 => "north",
                1 => "south",
                2 => "west",
                _ => "east",
            };
            State::Str(direction.into())
        } else {
            State::Int(val)
        };
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![(key.into(), state)],
        });
    }
    if short == "piston" || short == "sticky_piston" || short == "observer" {
        let facing = prop("facing").unwrap_or("north");
        let value = match facing {
            "down" => 0,
            "up" => 1,
            "north" => 2,
            "south" => 3,
            "west" => 4,
            "east" => 5,
            _ => return None,
        };
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![("facing_direction".into(), State::Int(value))],
        });
    }
    if short == "redstone_wire" {
        let power = prop("power")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0);
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![("redstone_signal".into(), State::Int(power))],
        });
    }
    // Bedrock has distinct identifiers for the oxidized/waxed copper family.
    // These keep the palette name; unknown copper attachments still require
    // an explicit match below rather than a prefix-based guess.
    const COPPER_IDS: &[&str] = &[
        "copper_block",
        "exposed_copper",
        "weathered_copper",
        "oxidized_copper",
        "waxed_copper_block",
        "waxed_exposed_copper",
        "waxed_weathered_copper",
        "waxed_oxidized_copper",
        "cut_copper",
        "exposed_cut_copper",
        "weathered_cut_copper",
        "oxidized_cut_copper",
        "waxed_cut_copper",
        "waxed_exposed_cut_copper",
        "waxed_weathered_cut_copper",
        "waxed_oxidized_cut_copper",
        "copper_bulb",
        "exposed_copper_bulb",
        "weathered_copper_bulb",
        "oxidized_copper_bulb",
        "waxed_copper_bulb",
        "waxed_exposed_copper_bulb",
        "waxed_weathered_copper_bulb",
        "waxed_oxidized_copper_bulb",
        "copper_grate",
        "exposed_copper_grate",
        "weathered_copper_grate",
        "oxidized_copper_grate",
        "waxed_copper_grate",
        "waxed_exposed_copper_grate",
        "waxed_weathered_copper_grate",
        "waxed_oxidized_copper_grate",
        "copper_door",
        "exposed_copper_door",
        "weathered_copper_door",
        "oxidized_copper_door",
        "waxed_copper_door",
        "waxed_exposed_copper_door",
        "waxed_weathered_copper_door",
        "waxed_oxidized_copper_door",
        "copper_trapdoor",
        "exposed_copper_trapdoor",
        "weathered_copper_trapdoor",
        "oxidized_copper_trapdoor",
        "waxed_copper_trapdoor",
        "waxed_exposed_copper_trapdoor",
        "waxed_weathered_copper_trapdoor",
        "waxed_oxidized_copper_trapdoor",
        "copper_bars",
        "exposed_copper_bars",
        "weathered_copper_bars",
        "oxidized_copper_bars",
        "waxed_copper_bars",
        "waxed_exposed_copper_bars",
        "waxed_weathered_copper_bars",
        "waxed_oxidized_copper_bars",
        "copper_chain",
        "exposed_copper_chain",
        "weathered_copper_chain",
        "oxidized_copper_chain",
        "waxed_copper_chain",
        "waxed_exposed_copper_chain",
        "waxed_weathered_copper_chain",
        "waxed_oxidized_copper_chain",
        "copper_chest",
        "exposed_copper_chest",
        "weathered_copper_chest",
        "oxidized_copper_chest",
        "waxed_copper_chest",
        "waxed_exposed_copper_chest",
        "waxed_weathered_copper_chest",
        "waxed_oxidized_copper_chest",
    ];
    if COPPER_IDS.contains(&short) {
        return Some(plain(short));
    }
    if short.ends_with("_stairs") {
        let dir = match prop("facing")? {
            "east" => 0,
            "west" => 1,
            "south" => 2,
            "north" => 3,
            _ => return None,
        };
        return Some(Bedrock {
            name: format!("minecraft:{short}"),
            states: vec![
                (
                    "upside_down_bit".into(),
                    State::Byte(i8::from(prop("half") == Some("top"))),
                ),
                ("weirdo_direction".into(), State::Int(dir)),
            ],
        });
    }
    if short.ends_with("_slab") {
        return Some(match prop("type") {
            Some("double") => plain(&format!("{}_double_slab", short.trim_end_matches("_slab"))),
            ty => Bedrock {
                name: format!("minecraft:{short}"),
                states: vec![(
                    "top_slot_bit".into(),
                    State::Byte(i8::from(ty == Some("top"))),
                )],
            },
        });
    }
    // Common stateful families whose Bedrock identifier is shared with Java.
    // Their Java-only properties intentionally fall back to Bedrock defaults.
    const SIMPLE_FAMILIES: &[&str] = &[
        "_fence",
        "_button",
        "_pressure_plate",
        "_sign",
        "_wall_sign",
        "_hanging_sign",
        "_wall_hanging_sign",
    ];
    if SIMPLE_FAMILIES.iter().any(|suffix| short.ends_with(suffix))
        && t.same.iter().any(|s| s == short)
    {
        return Some(plain(short));
    }
    const COMMON_SIMPLE: &[&str] = &[
        "amethyst_cluster",
        "ancient_debris",
        "anvil",
        "azalea",
        "bamboo",
        "bamboo_block",
        "bamboo_mosaic",
        "beacon",
        "bee_nest",
        "beehive",
        "bell",
        "big_dripleaf",
        "blackstone",
        "brewing_stand",
        "brown_mushroom",
        "brown_mushroom_block",
        "cactus",
        "campfire",
        "cartography_table",
        "carved_pumpkin",
        "cauldron",
        "chain",
        "chiseled_bookshelf",
        "chiseled_deepslate",
        "chiseled_nether_bricks",
        "chiseled_polished_blackstone",
        "chiseled_quartz_block",
        "chiseled_red_sandstone",
        "chiseled_stone_bricks",
        "chiseled_tuff",
        "chiseled_tuff_bricks",
        "chorus_flower",
        "chorus_plant",
        "coarse_dirt",
        "cobweb",
        "comparator",
        "composter",
        "conduit",
        "copper_block",
        "copper_ore",
        "copper_bars",
        "copper_bulb",
        "copper_chain",
        "copper_door",
        "copper_grate",
        "copper_trapdoor",
        "cracked_deepslate_bricks",
        "cracked_deepslate_tiles",
        "cracked_nether_bricks",
        "cracked_polished_blackstone_bricks",
        "cracked_stone_bricks",
        "crafting_table",
        "creeper_head",
        "cut_copper",
        "daylight_detector",
        "dead_bush",
        "decorated_pot",
        "deepslate_coal_ore",
        "deepslate_copper_ore",
        "deepslate_diamond_ore",
        "deepslate_emerald_ore",
        "deepslate_gold_ore",
        "deepslate_iron_ore",
        "deepslate_lapis_ore",
        "deepslate_redstone_ore",
        "dried_kelp_block",
        "dripstone_block",
        "end_rod",
        "end_stone_bricks",
        "ender_chest",
        "exposed_copper",
        "exposed_cut_copper",
        "farmland",
        "fern",
        "fire",
        "fletching_table",
        "flower_pot",
        "flowering_azalea",
        "glow_lichen",
        "golden_dandelion",
        "grass_block",
        "grindstone",
        "hanging_roots",
        "heavy_core",
        "honeycomb_block",
        "hopper",
        "iron_bars",
        "iron_chain",
        "jack_o_lantern",
        "jukebox",
        "ladder",
        "lectern",
        "lightning_rod",
        "lodestone",
        "loom",
        "magma_block",
        "mangrove_roots",
        "melon_stem",
        "moss_carpet",
        "mossy_stone_bricks",
        "muddy_mangrove_roots",
        "mushroom_stem",
        "nether_brick_fence",
        "nether_gold_ore",
        "nether_quartz_ore",
        "nether_wart",
        "nether_wart_block",
        "note_block",
        "oxidized_copper",
        "oxidized_cut_copper",
        "pale_moss_block",
        "pale_moss_carpet",
        "pointed_dripstone",
        "powder_snow",
        "prismarine",
        "prismarine_bricks",
        "pumpkin_stem",
        "purpur_pillar",
        "quartz_pillar",
        "red_mushroom",
        "red_mushroom_block",
        "redstone_lamp",
        "reinforced_deepslate",
        "resin_block",
        "resin_bricks",
        "rooted_dirt",
        "scaffolding",
        "sculk",
        "sculk_catalyst",
        "sculk_shrieker",
        "sculk_vein",
        "sea_pickle",
        "seagrass",
        "shroomlight",
        "skeleton_skull",
        "smooth_quartz",
        "soul_campfire",
        "soul_sand",
        "soul_soil",
        "spore_blossom",
        "stonecutter",
        "stripped_acacia_log",
        "stripped_acacia_wood",
        "stripped_birch_log",
        "stripped_birch_wood",
        "stripped_cherry_log",
        "stripped_cherry_wood",
        "stripped_crimson_hyphae",
        "stripped_crimson_stem",
        "stripped_dark_oak_log",
        "stripped_dark_oak_wood",
        "stripped_jungle_log",
        "stripped_jungle_wood",
        "stripped_mangrove_log",
        "stripped_mangrove_wood",
        "stripped_oak_log",
        "stripped_oak_wood",
        "stripped_spruce_log",
        "stripped_spruce_wood",
        "stripped_warped_hyphae",
        "stripped_warped_stem",
        "sugar_cane",
        "tnt",
        "torchflower",
        "tuff_bricks",
        "turtle_egg",
        "vault",
        "vine",
        "warped_fungus",
        "warped_nylium",
        "warped_roots",
        "warped_wart_block",
        "waxed_copper_block",
        "waxed_cut_copper",
        "weathered_copper",
        "weathered_cut_copper",
        "weeping_vines",
        "wither_rose",
    ];
    if COMMON_SIMPLE.contains(&short) {
        return Some(plain(short));
    }
    const COMMON_PLANTS_AND_REDSTONE: &[&str] = &[
        "activator_rail",
        "allium",
        "azure_bluet",
        "blue_orchid",
        "brain_coral",
        "brain_coral_block",
        "brain_coral_fan",
        "brown_mushroom",
        "bubble_coral",
        "bubble_coral_block",
        "bubble_coral_fan",
        "carrots",
        "cave_vines",
        "cornflower",
        "dandelion",
        "dead_brain_coral",
        "dead_brain_coral_block",
        "dead_brain_coral_fan",
        "dead_bubble_coral",
        "dead_bubble_coral_block",
        "dead_bubble_coral_fan",
        "dead_fire_coral",
        "dead_fire_coral_block",
        "dead_fire_coral_fan",
        "dead_horn_coral",
        "dead_horn_coral_block",
        "dead_horn_coral_fan",
        "dead_tube_coral",
        "dead_tube_coral_block",
        "dead_tube_coral_fan",
        "detector_rail",
        "fire_coral",
        "fire_coral_block",
        "fire_coral_fan",
        "flowering_azalea",
        "frosted_ice",
        "glow_item_frame",
        "horn_coral",
        "horn_coral_block",
        "horn_coral_fan",
        "iron_door",
        "iron_trapdoor",
        "kelp",
        "lever",
        "lilac",
        "lily_of_the_valley",
        "lily_pad",
        "melon_stem",
        "nether_sprouts",
        "orange_tulip",
        "oxeye_daisy",
        "peony",
        "pink_tulip",
        "poppy",
        "potatoes",
        "powered_rail",
        "rail",
        "red_mushroom",
        "red_tulip",
        "repeater",
        "rose_bush",
        "short_grass",
        "small_dripleaf",
        "sniffer_egg",
        "soul_fire",
        "soul_wall_torch",
        "spruce_sapling",
        "stone_button",
        "stone_pressure_plate",
        "sunflower",
        "sweet_berry_bush",
        "tall_grass",
        "tall_seagrass",
        "torchflower_crop",
        "tripwire_hook",
        "tube_coral",
        "tube_coral_block",
        "tube_coral_fan",
        "tuff_bricks",
        "twisting_vines",
        "warped_fungus",
        "wheat",
        "white_tulip",
        "wither_rose",
        "zombie_head",
    ];
    if COMMON_PLANTS_AND_REDSTONE.contains(&short) {
        return Some(plain(short));
    }
    for w in t
        .wood
        .iter()
        .map(String::as_str)
        .chain(STONE_SHAPES.iter().copied())
    {
        if short == format!("{w}_stairs") {
            let dir = match prop("facing")? {
                "east" => 0,
                "west" => 1,
                "south" => 2,
                "north" => 3,
                _ => return None,
            };
            return Some(Bedrock {
                name: format!("minecraft:{short}"),
                states: vec![
                    (
                        "upside_down_bit".into(),
                        State::Byte(i8::from(prop("half") == Some("top"))),
                    ),
                    ("weirdo_direction".into(), State::Int(dir)),
                ],
            });
        }
        if short == format!("{w}_slab") {
            return Some(match prop("type") {
                Some("double") => plain(&format!("{w}_double_slab")),
                ty => Bedrock {
                    name: format!("minecraft:{short}"),
                    states: vec![(
                        "top_slot_bit".into(),
                        State::Byte(i8::from(ty == Some("top"))),
                    )],
                },
            });
        }
        if short == format!("{w}_log") {
            let axis = prop("axis").unwrap_or("y");
            return Some(Bedrock {
                name: format!("minecraft:{short}"),
                states: vec![("pillar_axis".into(), State::Str(axis.into()))],
            });
        }
    }
    let colors = [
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
    for color in colors {
        for family in ["bed", "banner", "shulker_box"] {
            if short == format!("{color}_{family}") || short == format!("{color}_wall_banner") {
                return Some(plain(short));
            }
        }
    }
    if let Some(color) = colors.iter().find(|c| short == format!("{c}_wool")) {
        return Some(Bedrock {
            name: format!("minecraft:{color}_wool"),
            states: Vec::new(),
        });
    }
    if let Some(n) = t.renamed.get(short) {
        return Some(plain(n));
    }
    t.same.iter().any(|s| s == short).then(|| plain(short))
}

/// Little-endian NBT, just the tags a structure file needs.
struct Le(Vec<u8>);

impl Le {
    fn head(&mut self, tag: u8, name: &str) {
        self.0.push(tag);
        self.0.extend((name.len() as u16).to_le_bytes());
        self.0.extend(name.as_bytes());
    }
    fn int(&mut self, name: &str, v: i32) {
        self.head(3, name);
        self.0.extend(v.to_le_bytes());
    }
    fn string_payload(&mut self, s: &str) {
        self.0.extend((s.len() as u16).to_le_bytes());
        self.0.extend(s.as_bytes());
    }
    fn string(&mut self, name: &str, s: &str) {
        self.head(8, name);
        self.string_payload(s);
    }
    fn byte(&mut self, name: &str, v: i8) {
        self.head(1, name);
        self.0.push(v as u8);
    }
    fn list(&mut self, name: &str, tag: u8, len: usize) {
        self.head(9, name);
        self.0.push(tag);
        self.0.extend((len as i32).to_le_bytes());
    }
    fn int_list(&mut self, name: &str, v: &[i32]) {
        self.list(name, 3, v.len());
        for x in v {
            self.0.extend(x.to_le_bytes());
        }
    }
    fn compound(&mut self, name: &str) {
        self.head(10, name);
    }
    fn end(&mut self) {
        self.0.push(0);
    }
}

/// What `save_mcstructure` wrote.
#[derive(Debug, Clone)]
pub struct McstructureSummary {
    pub region: IBox,
    /// Blocks written (not air).
    pub blocks: u64,
    /// Java blocks with no Bedrock twin, left as air: `(id, count)`, most first.
    pub unmapped: Vec<(String, u64)>,
}

/// Most cells one file may span: the index lists are held in memory and a
/// structure block loads far less than this anyway.
const MAX_CELLS: u64 = 32_000_000;

/// Block version tag Bedrock stores with each palette entry.
const BLOCK_VERSION: i32 = 18_090_528;

impl World {
    /// Writes `region` (by default every block) as a Bedrock `.mcstructure`.
    /// Blocks without a Bedrock equivalent come out as air and are listed in
    /// the summary (and warned about), so a file never holds an invalid id.
    pub fn save_mcstructure(
        &self,
        path: &Path,
        region: Option<IBox>,
        report: &dyn Report,
    ) -> Result<McstructureSummary> {
        let region = match region {
            Some(r) => r,
            None => self.bounds().ok_or(CanteraError::EmptyWorld)?,
        };
        let size = region.size();
        let cells = u64::from(size.x) * u64::from(size.y) * u64::from(size.z);
        if cells > MAX_CELLS {
            return Err(CanteraError::TooLarge {
                cells,
                limit: MAX_CELLS,
            });
        }
        let mut palette: Vec<Bedrock> = vec![plain("air")];
        let mut index_of: FxHashMap<Bedrock, i32> = FxHashMap::default();
        index_of.insert(plain("air"), 0);
        let mut by_block: FxHashMap<BlockId, Option<i32>> = FxHashMap::default();
        let mut unmapped: FxHashMap<String, u64> = FxHashMap::default();
        let mut indices: Vec<i32> = Vec::with_capacity(cells as usize);
        let mut blocks = 0u64;
        for x in 0..size.x as i32 {
            for y in 0..size.y as i32 {
                for z in 0..size.z as i32 {
                    let b = self.get(region.min + IVec3::new(x, y, z));
                    if b.is_air() {
                        indices.push(0);
                        continue;
                    }
                    let slot = *by_block.entry(b).or_insert_with(|| {
                        to_bedrock(&b.name()).map(|bd| {
                            *index_of.entry(bd.clone()).or_insert_with(|| {
                                palette.push(bd);
                                palette.len() as i32 - 1
                            })
                        })
                    });
                    match slot {
                        Some(i) => {
                            blocks += 1;
                            indices.push(i);
                        }
                        None => {
                            *unmapped.entry(base_id(&b.name()).to_string()).or_default() += 1;
                            indices.push(0);
                        }
                    }
                }
            }
        }
        let mut unmapped: Vec<(String, u64)> = unmapped.into_iter().collect();
        unmapped.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (id, _) in &unmapped {
            report.warn(Warning::NoBedrockEquivalent { id: id.clone() });
        }
        let dropped = self.entities(Some(&region)).len();
        if dropped > 0 {
            report.warn(Warning::BlockEntitiesDropped { count: dropped });
        }

        let mut n = Le(Vec::new());
        n.compound("");
        n.int("format_version", 1);
        n.int_list("size", &[size.x as i32, size.y as i32, size.z as i32]);
        n.compound("structure");
        n.list("block_indices", 9, 2);
        for layer in 0..2 {
            n.0.push(3);
            n.0.extend((indices.len() as i32).to_le_bytes());
            for &i in &indices {
                n.0.extend((if layer == 0 { i } else { -1 }).to_le_bytes());
            }
        }
        n.list("entities", 10, 0);
        n.compound("palette");
        n.compound("default");
        n.list("block_palette", 10, palette.len());
        for b in &palette {
            n.string("name", &b.name);
            n.compound("states");
            for (k, v) in &b.states {
                match v {
                    State::Byte(x) => n.byte(k, *x),
                    State::Int(x) => n.int(k, *x),
                    State::Str(s) => n.string(k, s),
                }
            }
            n.end();
            n.int("version", BLOCK_VERSION);
            n.end();
        }
        n.compound("block_position_data");
        n.end();
        n.end(); // default
        n.end(); // palette
        n.end(); // structure
        n.int_list("structure_world_origin", &[0, 0, 0]);
        n.end();

        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("build");
        let tmp = path.with_file_name(format!("{file_name}.tmp"));
        let written = std::fs::write(&tmp, &n.0).and_then(|()| std::fs::rename(&tmp, path));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(McstructureSummary {
            region,
            blocks,
            unmapped,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_core::CollectReport;

    fn block(name: &str) -> BlockId {
        BlockId::parse(name).unwrap()
    }

    fn find(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn mcstructure_unmapped_block_is_reported_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = World::new();
        w.set(IVec3::new(0, 0, 0), block("stone"));
        w.set(IVec3::new(1, 0, 0), block("cake[bites=0]"));
        let report = CollectReport::default();
        let path = dir.path().join("a.mcstructure");
        let s = w.save_mcstructure(&path, None, &report).unwrap();
        assert_eq!(s.blocks, 1);
        assert_eq!(s.unmapped, vec![("minecraft:cake".to_string(), 1)]);
        assert_eq!(report.warnings().len(), 1);
        let bytes = std::fs::read(&path).unwrap();
        assert!(find(&bytes, b"minecraft:stone"));
        assert!(!find(&bytes, b"cake"), "no invented id in the file");
        assert!(!dir.path().join("a.mcstructure.tmp").exists());
    }

    #[test]
    fn mcstructure_is_little_endian_with_indices_x_y_z() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = World::new();
        // 2 wide (x), 2 tall (y), 1 long (z): index = (x * 2 + y) * 1 + z.
        w.set(IVec3::new(0, 0, 0), block("stone"));
        w.set(IVec3::new(1, 1, 0), block("oak_planks"));
        let path = dir.path().join("a.mcstructure");
        w.save_mcstructure(&path, None, &cantera_core::NoReport)
            .unwrap();
        let b = std::fs::read(&path).unwrap();
        assert_eq!(&b[..3], &[10, 0, 0], "compound tag, empty name (LE length)");
        // size list: tag 9, name "size", int type, len 3 (LE), then 2,2,1.
        let at = b.windows(4).position(|w| w == b"size").unwrap() + 4;
        assert_eq!(&b[at..at + 5], &[3, 3, 0, 0, 0]);
        assert_eq!(&b[at + 5..at + 17], &[2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0]);
        let at = b.windows(13).position(|w| w == b"block_indices").unwrap() + 13;
        // list of 2 lists; first holds 4 ints: stone, air, air, planks.
        assert_eq!(&b[at..at + 5], &[9, 2, 0, 0, 0]);
        assert_eq!(&b[at + 5..at + 10], &[3, 4, 0, 0, 0]);
        let ints: Vec<i32> = b[at + 10..at + 26]
            .chunks(4)
            .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(ints, vec![1, 0, 0, 2]);
    }

    #[test]
    fn stairs_slabs_and_logs_translate_their_states() {
        let s = to_bedrock("minecraft:oak_stairs[facing=south,half=top,shape=straight]").unwrap();
        assert_eq!(s.name, "minecraft:oak_stairs");
        assert!(s
            .states
            .contains(&("weirdo_direction".into(), State::Int(2))));
        assert!(s
            .states
            .contains(&("upside_down_bit".into(), State::Byte(1))));
        let l = to_bedrock("minecraft:birch_log[axis=x]").unwrap();
        assert!(l
            .states
            .contains(&("pillar_axis".into(), State::Str("x".into()))));
        assert_eq!(
            to_bedrock("minecraft:oak_slab[type=double]").unwrap().name,
            "minecraft:oak_double_slab"
        );
        assert_eq!(
            to_bedrock("minecraft:bricks").unwrap().name,
            "minecraft:brick_block"
        );
        assert!(to_bedrock("minecraft:cake").is_none());
        assert!(to_bedrock("minecraft:oak_stairs[facing=up]").is_none());
    }

    #[test]
    fn bedrock_family_states_translate() {
        let door =
            to_bedrock("minecraft:oak_door[facing=east,half=upper,open=true,hinge=right]").unwrap();
        assert!(door.states.contains(&("direction".into(), State::Int(0))));
        assert!(door
            .states
            .contains(&("upper_block_bit".into(), State::Byte(1))));
        let trap = to_bedrock("minecraft:oak_trapdoor[facing=north,half=top,open=true]").unwrap();
        assert!(trap
            .states
            .contains(&("upside_down_bit".into(), State::Byte(1))));
        let torch = to_bedrock("minecraft:wall_torch[facing=east")
            .or_else(|| to_bedrock("minecraft:wall_torch[facing=east]"))
            .unwrap();
        assert!(torch
            .states
            .contains(&("torch_facing_direction".into(), State::Str("east".into()))));
        assert_eq!(
            to_bedrock("minecraft:red_wool").unwrap().name,
            "minecraft:red_wool"
        );
    }

    #[test]
    fn wall_connections_translate() {
        let wall = to_bedrock(
            "minecraft:cobblestone_wall[north=low,east=tall,south=none,west=none,up=true]",
        )
        .unwrap();
        assert!(wall.states.contains(&(
            "wall_connection_type_north".into(),
            State::Str("short".into())
        )));
        assert!(wall.states.contains(&(
            "wall_connection_type_east".into(),
            State::Str("tall".into())
        )));
        assert!(wall
            .states
            .contains(&("wall_post_bit".into(), State::Byte(1))));
    }

    #[test]
    fn fence_gate_states_translate() {
        let gate =
            to_bedrock("minecraft:oak_fence_gate[facing=west,open=true,in_wall=true]").unwrap();
        assert!(gate.states.contains(&("direction".into(), State::Int(1))));
        assert!(gate.states.contains(&("open_bit".into(), State::Byte(1))));
        assert!(gate
            .states
            .contains(&("in_wall_bit".into(), State::Byte(1))));
    }

    #[test]
    fn water_depth_translates() {
        assert!(to_bedrock("minecraft:water[level=7]")
            .unwrap()
            .states
            .contains(&("liquid_depth".into(), State::Int(7))));
    }

    #[test]
    fn chest_facing_translates() {
        assert!(to_bedrock("minecraft:chest[facing=east]")
            .unwrap()
            .states
            .contains(&("facing_direction".into(), State::Int(5))));
    }

    #[test]
    fn colored_wool_uses_split_ids() {
        assert_eq!(
            to_bedrock("minecraft:light_blue_wool").unwrap().name,
            "minecraft:light_blue_wool"
        );
    }

    #[test]
    fn copper_stairs_translate() {
        let stairs =
            to_bedrock("minecraft:oxidized_cut_copper_stairs[facing=north,half=top]").unwrap();
        assert!(stairs
            .states
            .contains(&("weirdo_direction".into(), State::Int(3))));
        assert!(stairs
            .states
            .contains(&("upside_down_bit".into(), State::Byte(1))));
    }

    #[test]
    fn redstone_wire_signal_translates() {
        assert!(to_bedrock("minecraft:redstone_wire[power=11]")
            .unwrap()
            .states
            .contains(&("redstone_signal".into(), State::Int(11))));
    }

    #[test]
    fn piston_facing_translates() {
        assert!(to_bedrock("minecraft:piston[facing=west]")
            .unwrap()
            .states
            .contains(&("facing_direction".into(), State::Int(4))));
    }

    #[test]
    fn bedrock_coverage_threshold() {
        let blocks = &cantera_core::registry::BlockRegistry::bundled().blocks;
        let eligible: Vec<_> = blocks
            .iter()
            .filter(|b| {
                b.added.as_str() <= "26.2"
                    && ![
                        "air",
                        "cave_air",
                        "void_air",
                        "structure_void",
                        "barrier",
                        "light",
                        "moving_piston",
                        "piston_head",
                        "water",
                        "lava",
                    ]
                    .iter()
                    .any(|n| b.id == format!("minecraft:{n}"))
            })
            .collect();
        let mapped = eligible
            .iter()
            .filter(|b| to_bedrock(&b.id).is_some())
            .count();
        let pct = mapped as f64 * 100.0 / eligible.len() as f64;
        eprintln!(
            "Bedrock mapping coverage: {mapped}/{} ({pct:.1}%)",
            eligible.len()
        );
        assert!(
            pct >= 70.0,
            "Bedrock mapping coverage {pct:.1}% is below 70%"
        );
    }

    #[test]
    fn a_sparse_build_spanning_too_many_cells_is_refused_not_allocated() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = World::new();
        w.set(IVec3::new(0, 0, 0), block("stone"));
        w.set(IVec3::new(400, 100, 1000), block("stone"));
        let e = w.save_mcstructure(
            &dir.path().join("a.mcstructure"),
            None,
            &cantera_core::NoReport,
        );
        assert!(matches!(e, Err(CanteraError::TooLarge { .. })), "{e:?}");
        assert!(!dir.path().join("a.mcstructure").exists());
    }

    #[test]
    fn empty_world_cannot_be_saved() {
        let dir = tempfile::tempdir().unwrap();
        let e = World::new().save_mcstructure(
            &dir.path().join("a.mcstructure"),
            None,
            &cantera_core::NoReport,
        );
        assert!(matches!(e, Err(CanteraError::EmptyWorld)));
    }
}

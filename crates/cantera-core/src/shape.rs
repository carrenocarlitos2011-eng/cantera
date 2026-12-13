//! What a block looks like beyond the full cube: slabs, stairs, doors,
//! trapdoors, plants, posts, thin layers, and which textures stand in for
//! blocks the texture library has no cube model for. Decided from the block
//! id and its state (`minecraft:oak_stairs[facing=east,half=bottom]`).

use crate::blockstate::{base_id, properties};
use std::collections::BTreeMap;

/// A box inside a cell, in sixteenths: `(min, max)`.
pub type Box16 = ([u8; 3], [u8; 3]);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// A full cube, drawn only where its faces are visible.
    Cube,
    /// Smaller boxes; every face of every box is drawn.
    Boxes(Vec<Box16>),
    /// Two crossed planes, as flowers and grass.
    Cross,
}

/// The shape of every plain block, for lookups that return a reference.
pub static CUBE: Shape = Shape::Cube;

/// Plants drawn as two crossed planes (besides the `*_sapling` and
/// `*_tulip` families).
const CROSS: [&str; 22] = [
    "short_grass",
    "grass",
    "tall_grass",
    "fern",
    "large_fern",
    "dead_bush",
    "dandelion",
    "poppy",
    "blue_orchid",
    "allium",
    "azure_bluet",
    "oxeye_daisy",
    "cornflower",
    "lily_of_the_valley",
    "wither_rose",
    "lilac",
    "rose_bush",
    "peony",
    "sugar_cane",
    "sweet_berry_bush",
    "red_mushroom",
    "brown_mushroom",
];

fn name_of(id: &str) -> &str {
    let id = base_id(id);
    id.strip_prefix("minecraft:").unwrap_or(id)
}

fn bottom_half() -> Box16 {
    ([0, 0, 0], [16, 8, 16])
}

fn top_half() -> Box16 {
    ([0, 8, 0], [16, 16, 16])
}

/// `north`, `east`, `south`, `west` as (dx, dz).
fn dir_vec(name: &str) -> (i8, i8) {
    match name {
        "east" => (1, 0),
        "south" => (0, 1),
        "west" => (-1, 0),
        _ => (0, -1),
    }
}

/// The 8 x 8 corner of the cell that lies towards both `a` and `b`.
fn quadrant(a: (i8, i8), b: (i8, i8), lo_y: u8, hi_y: u8) -> Box16 {
    let x = if a.0 + b.0 > 0 { 8 } else { 0 };
    let z = if a.1 + b.1 > 0 { 8 } else { 0 };
    ([x, lo_y, z], [x + 8, hi_y, z + 8])
}

fn stairs(props: &BTreeMap<String, String>) -> Shape {
    let top = props.get("half").is_some_and(|h| h == "top");
    let facing = props.get("facing").map_or("north", String::as_str);
    let facing = if ["north", "east", "south", "west"].contains(&facing) {
        facing
    } else {
        "north"
    };
    let (back, (lo_y, hi_y)) = (dir_vec(facing), if top { (0, 8) } else { (8, 16) });
    let front = (-back.0, -back.1);
    // Seen from above looking towards `facing`, left is counter-clockwise.
    let left = (back.1, -back.0);
    let right = (-back.1, back.0);
    // The tall step sits on the side the stairs face.
    let bar = match facing {
        "east" => ([8, lo_y, 0], [16, hi_y, 16]),
        "west" => ([0, lo_y, 0], [8, hi_y, 16]),
        "south" => ([0, lo_y, 8], [16, hi_y, 16]),
        _ => ([0, lo_y, 0], [16, hi_y, 8]),
    };
    let base = if top { top_half() } else { bottom_half() };
    let step = match props.get("shape").map(String::as_str) {
        Some("outer_left") => vec![quadrant(back, left, lo_y, hi_y)],
        Some("outer_right") => vec![quadrant(back, right, lo_y, hi_y)],
        Some("inner_left") => vec![bar, quadrant(front, left, lo_y, hi_y)],
        Some("inner_right") => vec![bar, quadrant(front, right, lo_y, hi_y)],
        _ => vec![bar],
    };
    Shape::Boxes([vec![base], step].concat())
}

/// A post plus the arms that `props` say are connected; `arm` gives the
/// box of one arm from its direction name and its state value.
fn with_arms(
    post: Box16,
    props: &BTreeMap<String, String>,
    arm: impl Fn(&str, &str) -> Option<Box16>,
) -> Vec<Box16> {
    let mut boxes = vec![post];
    for dir in ["north", "east", "south", "west"] {
        if let Some(b) = props.get(dir).and_then(|v| arm(dir, v)) {
            boxes.push(b);
        }
    }
    boxes
}

fn fence(props: &BTreeMap<String, String>) -> Shape {
    // Two rails of 2 x 3 sixteenths, from the post to the edge of the cell.
    let rails = |dir: &str| -> [Box16; 2] {
        let span = |lo: u8, hi: u8| match dir {
            "north" => ([7, lo, 0], [9, hi, 6]),
            "south" => ([7, lo, 10], [9, hi, 16]),
            "west" => ([0, lo, 7], [6, hi, 9]),
            _ => ([10, lo, 7], [16, hi, 9]),
        };
        [span(6, 9), span(12, 15)]
    };
    let mut boxes = vec![([6, 0, 6], [10, 16, 10])];
    for dir in ["north", "east", "south", "west"] {
        if props.get(dir).is_some_and(|v| v == "true") {
            boxes.extend(rails(dir));
        }
    }
    Shape::Boxes(boxes)
}

fn fence_gate(props: &BTreeMap<String, String>) -> Shape {
    let facing = props.get("facing").map_or("north", String::as_str);
    let along_x = matches!(facing, "north" | "south");
    if !props.get("open").is_some_and(|v| v == "true") {
        return Shape::Boxes(vec![if along_x {
            ([0, 5, 7], [16, 16, 9])
        } else {
            ([7, 5, 0], [9, 16, 16])
        }]);
    }
    // Two posts at the ends and two leaves swung towards `facing`.
    let (dx, dz) = dir_vec(facing);
    let leaf = |end: u8| -> Box16 {
        let (lo, hi) = if end == 0 { (0, 2) } else { (14, 16) };
        let swing = |d: i8| if d > 0 { (9, 16) } else { (0, 7) };
        if along_x {
            let (a, b) = swing(dz);
            ([lo, 5, a], [hi, 16, b])
        } else {
            let (a, b) = swing(dx);
            ([a, 5, lo], [b, 16, hi])
        }
    };
    let post = |end: u8| -> Box16 {
        let (lo, hi) = if end == 0 { (0, 2) } else { (14, 16) };
        if along_x {
            ([lo, 5, 7], [hi, 16, 9])
        } else {
            ([7, 5, lo], [9, 16, hi])
        }
    };
    Shape::Boxes(vec![post(0), post(1), leaf(0), leaf(1)])
}

fn wall(props: &BTreeMap<String, String>) -> Shape {
    let height = |v: &str| match v {
        "low" => Some(14),
        "tall" => Some(16),
        _ => None,
    };
    let value = |dir: &str| props.get(dir).map_or("none", String::as_str);
    let no_post = props.get("up").is_some_and(|v| v == "false");
    // A straight run without a post is one continuous box.
    for (a, b, along_x) in [("east", "west", true), ("north", "south", false)] {
        if no_post && value(a) == value(b) {
            if let Some(h) = height(value(a)) {
                return Shape::Boxes(vec![if along_x {
                    ([0, 0, 5], [16, h, 11])
                } else {
                    ([5, 0, 0], [11, h, 16])
                }]);
            }
        }
    }
    Shape::Boxes(with_arms(([4, 0, 4], [12, 16, 12]), props, |dir, v| {
        let h = height(v)?;
        Some(match dir {
            "north" => ([5, 0, 0], [11, h, 4]),
            "south" => ([5, 0, 12], [11, h, 16]),
            "west" => ([0, 0, 5], [4, h, 11]),
            _ => ([12, 0, 5], [16, h, 11]),
        })
    }))
}

/// Beds are a 9/16 slab (the legs are left out).
fn bed() -> Shape {
    Shape::Boxes(vec![([0, 3, 0], [16, 9, 16])])
}

/// An anvil: base, waist and a top that runs along the axis its `facing`
/// turns a quarter clockwise.
fn anvil(props: &BTreeMap<String, String>) -> Shape {
    let along_x = matches!(
        props.get("facing").map(String::as_str),
        Some("north" | "south") | None
    );
    let top = if along_x {
        ([0, 10, 3], [16, 16, 13])
    } else {
        ([3, 10, 0], [13, 16, 16])
    };
    Shape::Boxes(vec![
        ([2, 0, 2], [14, 4, 14]),
        ([4, 4, 4], [12, 10, 12]),
        top,
    ])
}

/// A button: 6 x 4 x 2 on the floor, ceiling or the wall it leans on.
fn button(props: &BTreeMap<String, String>) -> Shape {
    let face = props.get("face").map_or("wall", String::as_str);
    let facing = props.get("facing").map_or("north", String::as_str);
    Shape::Boxes(vec![match (face, facing) {
        ("floor", _) => ([5, 0, 6], [11, 2, 10]),
        ("ceiling", _) => ([5, 14, 6], [11, 16, 10]),
        (_, "south") => ([5, 6, 0], [11, 10, 2]),
        (_, "east") => ([0, 6, 5], [2, 10, 11]),
        (_, "west") => ([14, 6, 5], [16, 10, 11]),
        _ => ([5, 6, 14], [11, 10, 16]),
    }])
}

fn chain(props: &BTreeMap<String, String>) -> Shape {
    Shape::Boxes(vec![match props.get("axis").map(String::as_str) {
        Some("x") => ([0, 7, 7], [16, 9, 9]),
        Some("z") => ([7, 7, 0], [9, 9, 16]),
        _ => ([7, 0, 7], [9, 16, 9]),
    }])
}

fn lantern(props: &BTreeMap<String, String>) -> Shape {
    let up = u8::from(props.get("hanging").is_some_and(|v| v == "true"));
    Shape::Boxes(vec![
        ([5, up, 5], [11, 7 + up, 11]),
        ([6, 7 + up, 6], [10, 9 + up, 10]),
    ])
}

fn pane(props: &BTreeMap<String, String>) -> Shape {
    Shape::Boxes(with_arms(([7, 0, 7], [9, 16, 9]), props, |dir, v| {
        (v == "true").then_some(match dir {
            "north" => ([7, 0, 0], [9, 16, 7]),
            "south" => ([7, 0, 9], [9, 16, 16]),
            "west" => ([0, 0, 7], [7, 16, 9]),
            _ => ([9, 0, 7], [16, 16, 9]),
        })
    }))
}

/// Thin 3/16 vertical panel on the side opposite `facing` (Minecraft door /
/// open trapdoor convention).
fn panel_facing(facing: &str) -> Box16 {
    match facing {
        "south" => ([0, 0, 0], [16, 16, 3]),
        "east" => ([0, 0, 0], [3, 16, 16]),
        "west" => ([13, 0, 0], [16, 16, 16]),
        _ => ([0, 0, 13], [16, 16, 16]), // north
    }
}

fn door(props: &BTreeMap<String, String>) -> Shape {
    let facing = props.get("facing").map(String::as_str).unwrap_or("north");
    let open = props.get("open").is_some_and(|v| v == "true");
    let right = props.get("hinge").is_some_and(|v| v == "right");
    let eff = if !open {
        facing
    } else {
        match (facing, right) {
            ("north", false) => "east",
            ("north", true) => "west",
            ("south", false) => "west",
            ("south", true) => "east",
            ("east", false) => "south",
            ("east", true) => "north",
            ("west", false) => "north",
            ("west", true) => "south",
            _ => facing,
        }
    };
    Shape::Boxes(vec![panel_facing(eff)])
}

fn trapdoor(props: &BTreeMap<String, String>) -> Shape {
    if props.get("open").is_some_and(|v| v == "true") {
        let facing = props.get("facing").map(String::as_str).unwrap_or("north");
        return Shape::Boxes(vec![panel_facing(facing)]);
    }
    if props.get("half").is_some_and(|v| v == "top") {
        Shape::Boxes(vec![([0, 13, 0], [16, 16, 16])])
    } else {
        Shape::Boxes(vec![([0, 0, 0], [16, 3, 16])])
    }
}

/// The shape to draw for a block id.
pub fn shape_of(id: &str) -> Shape {
    let name = name_of(id);
    let state = || properties(id);
    if name.ends_with("_slab") {
        return match state().get("type").map(String::as_str) {
            Some("top") => Shape::Boxes(vec![top_half()]),
            Some("double") => Shape::Cube,
            _ => Shape::Boxes(vec![bottom_half()]),
        };
    }
    if name.ends_with("_stairs") {
        return stairs(&state());
    }
    if name.ends_with("_trapdoor") {
        return trapdoor(&state());
    }
    if name.ends_with("_door") {
        return door(&state());
    }
    if name.ends_with("_carpet") {
        return Shape::Boxes(vec![([0, 0, 0], [16, 1, 16])]);
    }
    if name == "snow" {
        let layers = state()
            .get("layers")
            .and_then(|l| l.parse::<u8>().ok())
            .unwrap_or(1)
            .clamp(1, 8);
        return if layers == 8 {
            Shape::Cube
        } else {
            Shape::Boxes(vec![([0, 0, 0], [16, layers * 2, 16])])
        };
    }
    if name.ends_with("_fence_gate") {
        return fence_gate(&state());
    }
    if name.ends_with("_fence") {
        return fence(&state());
    }
    if name.ends_with("_wall") {
        return wall(&state());
    }
    if name.ends_with("_pane") || name == "iron_bars" {
        return pane(&state());
    }
    if name.ends_with("_bed") {
        return bed();
    }
    if matches!(name, "chest" | "trapped_chest" | "ender_chest") {
        return Shape::Boxes(vec![([1, 0, 1], [15, 14, 15])]);
    }
    if matches!(name, "anvil" | "chipped_anvil" | "damaged_anvil") {
        return anvil(&state());
    }
    if name.ends_with("_button") {
        return button(&state());
    }
    if name.ends_with("_pressure_plate") {
        return Shape::Boxes(vec![([1, 0, 1], [15, 1, 15])]);
    }
    if name == "ladder" {
        let facing = state().get("facing").cloned().unwrap_or_default();
        return Shape::Boxes(vec![panel_facing(&facing)]);
    }
    if name.ends_with("chain") {
        return chain(&state());
    }
    if name.ends_with("lantern") {
        return lantern(&state());
    }
    if name == "bell" {
        return Shape::Boxes(vec![([5, 6, 5], [11, 13, 11]), ([4, 13, 4], [12, 15, 12])]);
    }
    if matches!(name, "torch" | "redstone_torch" | "soul_torch") {
        return Shape::Boxes(vec![([7, 0, 7], [9, 10, 9])]);
    }
    if name.ends_with("_sapling") || name.ends_with("_tulip") || CROSS.contains(&name) {
        return Shape::Cross;
    }
    Shape::Cube
}

/// Blocks whose textures stand in for `id` when the texture library has
/// none: `id` itself first, then the full block it is made of.
pub fn texture_sources(id: &str) -> Vec<String> {
    let base = base_id(id);
    let mut out = vec![base.to_string()];
    let (ns, name) = base.split_once(':').unwrap_or(("minecraft", base));
    for suffix in [
        "_slab",
        "_stairs",
        "_wall",
        "_fence",
        "_fence_gate",
        "_pane",
    ] {
        if let Some(stem) = name.strip_suffix(suffix) {
            for candidate in [
                stem.to_string(),
                format!("{stem}s"),
                format!("{stem}_planks"),
                format!("{stem}_block"),
                format!("{stem}_bricks"),
            ] {
                out.push(format!("{ns}:{candidate}"));
            }
        }
    }
    if let Some(stem) = name.strip_suffix("_carpet") {
        out.push(format!("{ns}:{stem}_wool"));
        out.push(format!("{ns}:{stem}_block"));
    }
    if name == "snow" {
        out.push(format!("{ns}:snow_block"));
    }
    out
}

/// The multiplier a texture gets in the game's default biome, and which
/// faces (in the order +X, -X, +Y, -Y, +Z, -Z) it applies to.
pub fn tint_of(id: &str) -> Option<([u8; 3], [bool; 6])> {
    const GRASS: [u8; 3] = [145, 189, 89];
    const FOLIAGE: [u8; 3] = [119, 171, 47];
    const ALL: [bool; 6] = [true; 6];
    let name = name_of(id);
    match name {
        "grass_block" => Some((GRASS, [false, false, true, false, false, false])),
        "short_grass" | "grass" | "tall_grass" | "fern" | "large_fern" | "sugar_cane" => {
            Some((GRASS, ALL))
        }
        "spruce_leaves" => Some(([97, 153, 97], ALL)),
        "birch_leaves" => Some(([128, 167, 85], ALL)),
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves"
        | "mangrove_leaves" | "vine" => Some((FOLIAGE, ALL)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: [u8; 3] = [16, 16, 16];

    fn boxes(id: &str) -> Vec<Box16> {
        match shape_of(id) {
            Shape::Boxes(b) => b,
            other => panic!("{id}: {other:?}"),
        }
    }

    #[test]
    fn plain_blocks_are_cubes() {
        assert_eq!(shape_of("minecraft:stone"), Shape::Cube);
        assert_eq!(shape_of("minecraft:stone_bricks"), Shape::Cube);
        assert_eq!(shape_of("mod:thing"), Shape::Cube);
    }

    #[test]
    fn slabs_follow_their_type() {
        assert_eq!(boxes("minecraft:oak_slab"), [([0, 0, 0], [16, 8, 16])]);
        assert_eq!(
            boxes("minecraft:oak_slab[type=bottom,waterlogged=false]"),
            [([0, 0, 0], [16, 8, 16])]
        );
        assert_eq!(
            boxes("minecraft:oak_slab[type=top]"),
            [([0, 8, 0], [16, 16, 16])]
        );
        assert_eq!(shape_of("minecraft:oak_slab[type=double]"), Shape::Cube);
    }

    fn volume(b: &[Box16]) -> u32 {
        b.iter()
            .map(|(lo, hi)| (0..3).map(|i| (hi[i] - lo[i]) as u32).product::<u32>())
            .sum()
    }

    fn disjoint(b: &[Box16]) -> bool {
        b.iter().enumerate().all(|(i, a)| {
            b[i + 1..]
                .iter()
                .all(|c| (0..3).any(|k| a.1[k] <= c.0[k] || c.1[k] <= a.0[k]))
        })
    }

    #[test]
    fn stair_corners_cover_the_right_quadrants() {
        for half in ["bottom", "top"] {
            for facing in ["north", "east", "south", "west"] {
                let of = |shape: &str| {
                    boxes(&format!(
                        "minecraft:oak_stairs[facing={facing},half={half},shape={shape}]"
                    ))
                };
                for (shape, volume_16) in [
                    ("straight", 3072),
                    ("outer_left", 2560),
                    ("outer_right", 2560),
                    ("inner_left", 3584),
                    ("inner_right", 3584),
                ] {
                    let b = of(shape);
                    assert_eq!(volume(&b), volume_16, "{facing} {half} {shape}");
                    assert!(disjoint(&b), "{facing} {half} {shape}");
                }
            }
        }
        // Facing north, bottom: the back-left corner is the north-west one.
        let ol = boxes("minecraft:oak_stairs[facing=north,shape=outer_left]");
        assert_eq!(ol[1], ([0, 8, 0], [8, 16, 8]));
        let or = boxes("minecraft:oak_stairs[facing=north,shape=outer_right]");
        assert_eq!(or[1], ([8, 8, 0], [16, 16, 8]));
        let il = boxes("minecraft:oak_stairs[facing=north,shape=inner_left]");
        assert_eq!(il[2], ([0, 8, 8], [8, 16, 16]));
        let ir = boxes("minecraft:oak_stairs[facing=east,half=top,shape=inner_right]");
        assert_eq!(ir[2], ([0, 0, 8], [8, 8, 16]));
        let ow = boxes("minecraft:oak_stairs[facing=west,shape=outer_right]");
        assert_eq!(ow[1], ([0, 8, 0], [8, 16, 8]));
    }

    #[test]
    fn connected_fences_walls_and_panes_grow_arms() {
        let f = boxes("minecraft:oak_fence[east=true,north=true,south=false,west=false]");
        assert_eq!(f.len(), 5);
        assert!(f.contains(&([7, 6, 0], [9, 9, 6])));
        assert!(f.contains(&([10, 12, 7], [16, 15, 9])));
        let straight = boxes("minecraft:cobblestone_wall[east=low,up=false,west=low]");
        assert_eq!(straight, [([0, 0, 5], [16, 14, 11])]);
        let post = boxes("minecraft:cobblestone_wall[east=low,up=true,west=none]");
        assert_eq!(
            post,
            [([4, 0, 4], [12, 16, 12]), ([12, 0, 5], [16, 14, 11])]
        );
        let p = boxes("minecraft:glass_pane[north=true,south=true]");
        assert_eq!(p.len(), 3);
        assert!(p.contains(&([7, 0, 0], [9, 16, 7])) && p.contains(&([7, 0, 9], [9, 16, 16])));
        assert_eq!(boxes("minecraft:iron_bars[east=true]").len(), 2);
    }

    #[test]
    fn fence_gates_follow_facing_and_open() {
        assert_eq!(
            boxes("minecraft:oak_fence_gate[facing=north]"),
            [([0, 5, 7], [16, 16, 9])]
        );
        assert_eq!(
            boxes("minecraft:oak_fence_gate[facing=east]"),
            [([7, 5, 0], [9, 16, 16])]
        );
        let open = boxes("minecraft:oak_fence_gate[facing=north,open=true]");
        assert_eq!(open.len(), 4);
        assert!(open.contains(&([0, 5, 0], [2, 16, 7])));
        let open_south = boxes("minecraft:oak_fence_gate[facing=south,open=true]");
        assert!(open_south.contains(&([14, 5, 9], [16, 16, 16])));
    }

    #[test]
    fn common_small_blocks_have_their_own_boxes() {
        assert_eq!(
            boxes("minecraft:red_bed[facing=north,part=head]"),
            [([0, 3, 0], [16, 9, 16])]
        );
        assert_eq!(
            boxes("minecraft:chest[facing=north]"),
            [([1, 0, 1], [15, 14, 15])]
        );
        assert_eq!(boxes("minecraft:ender_chest"), [([1, 0, 1], [15, 14, 15])]);
        let anvil = boxes("minecraft:anvil[facing=north]");
        assert_eq!(anvil.len(), 3);
        assert_eq!(anvil[2], ([0, 10, 3], [16, 16, 13]));
        assert_eq!(
            boxes("minecraft:anvil[facing=east]")[2],
            ([3, 10, 0], [13, 16, 16])
        );
        assert_eq!(
            boxes("minecraft:stone_button[face=floor,facing=north]"),
            [([5, 0, 6], [11, 2, 10])]
        );
        assert_eq!(
            boxes("minecraft:oak_button[face=wall,facing=north]"),
            [([5, 6, 14], [11, 10, 16])]
        );
        assert_eq!(
            boxes("minecraft:oak_pressure_plate"),
            [([1, 0, 1], [15, 1, 15])]
        );
        // A ladder facing north leans on the wall to its south.
        assert_eq!(
            boxes("minecraft:ladder[facing=north]"),
            [([0, 0, 13], [16, 16, 16])]
        );
        assert_eq!(boxes("minecraft:chain[axis=y]"), [([7, 0, 7], [9, 16, 9])]);
        assert_eq!(boxes("minecraft:chain[axis=x]"), [([0, 7, 7], [16, 9, 9])]);
        let hung = boxes("minecraft:lantern[hanging=true]");
        let standing = boxes("minecraft:soul_lantern");
        assert_eq!(hung[0], ([5, 1, 5], [11, 8, 11]));
        assert_eq!(standing[0], ([5, 0, 5], [11, 7, 11]));
        assert_eq!(boxes("minecraft:bell").len(), 2);
    }

    #[test]
    fn stairs_rise_toward_their_facing() {
        let east = boxes("minecraft:oak_stairs[facing=east,half=bottom]");
        assert_eq!(east, [([0, 0, 0], [16, 8, 16]), ([8, 8, 0], [16, 16, 16])]);
        let north = boxes("minecraft:oak_stairs[facing=north,half=bottom]");
        assert_eq!(north[1], ([0, 8, 0], [16, 16, 8]));
        let south = boxes("minecraft:oak_stairs[facing=south]");
        assert_eq!(south[1], ([0, 8, 8], [16, 16, 16]));
        let west = boxes("minecraft:oak_stairs[facing=west]");
        assert_eq!(west[1], ([0, 8, 0], [8, 16, 16]));
        let upside_down = boxes("minecraft:oak_stairs[facing=east,half=top]");
        assert_eq!(
            upside_down,
            [([0, 8, 0], [16, 16, 16]), ([8, 0, 0], [16, 8, 16])]
        );
    }

    #[test]
    fn doors_and_trapdoors_are_thin_panels() {
        assert_eq!(
            boxes("minecraft:oak_door[facing=north,open=false]"),
            [([0, 0, 13], [16, 16, 16])]
        );
        assert_eq!(
            boxes("minecraft:oak_door[facing=north,open=true,hinge=left]"),
            [([0, 0, 0], [3, 16, 16])]
        );
        assert_eq!(
            boxes("minecraft:oak_trapdoor[half=top,open=false]"),
            [([0, 13, 0], [16, 16, 16])]
        );
        assert_eq!(
            boxes("minecraft:oak_trapdoor[facing=south,open=true]"),
            [([0, 0, 0], [16, 16, 3])]
        );
    }

    #[test]
    fn plants_are_crossed_planes() {
        for id in [
            "minecraft:short_grass",
            "minecraft:oak_sapling",
            "minecraft:red_tulip",
            "minecraft:poppy",
        ] {
            assert_eq!(shape_of(id), Shape::Cross, "{id}");
        }
    }

    #[test]
    fn thin_things() {
        assert_eq!(boxes("minecraft:white_carpet"), [([0, 0, 0], [16, 1, 16])]);
        assert_eq!(
            boxes("minecraft:snow[layers=3]"),
            [([0, 0, 0], [16, 6, 16])]
        );
        assert_eq!(shape_of("minecraft:snow[layers=8]"), Shape::Cube);
        assert_eq!(boxes("minecraft:oak_fence"), [([6, 0, 6], [10, 16, 10])]);
        assert_eq!(boxes("minecraft:stone_wall"), [([4, 0, 4], [12, 16, 12])]);
        assert_eq!(boxes("minecraft:glass_pane"), [([7, 0, 7], [9, 16, 9])]);
        assert_eq!(boxes("minecraft:torch"), [([7, 0, 7], [9, 10, 9])]);
        assert_eq!(shape_of("minecraft:wall_torch"), Shape::Cube);
    }

    #[test]
    fn boxes_stay_inside_the_cell() {
        for id in [
            "minecraft:oak_stairs[facing=east]",
            "minecraft:oak_slab[type=top]",
            "minecraft:oak_door[facing=west]",
            "minecraft:oak_trapdoor[half=bottom]",
            "minecraft:snow[layers=7]",
            "minecraft:oak_fence_gate",
        ] {
            for (min, max) in boxes(id) {
                assert!((0..3).all(|i| min[i] < max[i] && max[i] <= FULL[i]), "{id}");
            }
        }
    }

    #[test]
    fn stand_in_textures_name_the_full_block() {
        let s = texture_sources("minecraft:oak_stairs[facing=east]");
        assert_eq!(s[0], "minecraft:oak_stairs");
        assert!(s.contains(&"minecraft:oak_planks".to_string()));
        assert!(texture_sources("minecraft:stone_brick_slab")
            .contains(&"minecraft:stone_bricks".to_string()));
        assert!(texture_sources("minecraft:quartz_slab")
            .contains(&"minecraft:quartz_block".to_string()));
        assert!(texture_sources("minecraft:red_carpet").contains(&"minecraft:red_wool".to_string()));
        assert_eq!(texture_sources("minecraft:stone"), ["minecraft:stone"]);
    }

    #[test]
    fn grass_and_leaves_are_tinted_on_the_right_faces() {
        let (_, faces) = tint_of("minecraft:grass_block[snowy=false]").unwrap();
        assert_eq!(faces, [false, false, true, false, false, false]);
        assert!(tint_of("minecraft:oak_leaves[persistent=true]").unwrap().1 == [true; 6]);
        assert!(tint_of("minecraft:stone").is_none());
        assert!(tint_of("minecraft:azalea_leaves").is_none());
    }
}

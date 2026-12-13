use cantera_core::blockstate::properties;
use cantera_world::{BlockId, IBox, IVec3, Orient, PasteMode, Template, World};

fn block(name: &str) -> BlockId {
    BlockId::parse(name).unwrap()
}

fn put(w: &mut World, p: (i32, i32, i32), name: &str) {
    w.set(IVec3::new(p.0, p.1, p.2), block(name));
}

fn prop(w: &World, p: (i32, i32, i32), key: &str) -> Option<String> {
    properties(&w.get(IVec3::new(p.0, p.1, p.2)).name()).remove(key)
}

fn is(w: &World, p: (i32, i32, i32), key: &str, value: &str) -> bool {
    prop(w, p, key).as_deref() == Some(value)
}

/// `value` unless the state leaves `key` out, which means `default`.
fn is_or(w: &World, p: (i32, i32, i32), key: &str, value: &str, default: &str) -> bool {
    prop(w, p, key).unwrap_or_else(|| default.to_string()) == value
}

#[test]
fn fence_ring_t_cross_and_nether_isolation() {
    let mut w = World::new();
    for i in 0..5 {
        for p in [(i, 0, 0), (i, 0, 4), (0, 0, i), (4, 0, i)] {
            put(&mut w, p, "oak_fence");
        }
    }
    // A T and a + in a row, each on its own.
    for x in 30..=32 {
        put(&mut w, (x, 0, 0), "oak_fence");
    }
    put(&mut w, (31, 0, 1), "oak_fence");
    put(&mut w, (41, 0, 0), "oak_fence");
    put(&mut w, (40, 0, 0), "oak_fence");
    put(&mut w, (42, 0, 0), "oak_fence");
    put(&mut w, (41, 0, 1), "oak_fence");
    put(&mut w, (41, 0, -1), "oak_fence");
    // Gates join along their length only.
    put(&mut w, (10, 0, 10), "oak_fence");
    put(&mut w, (11, 0, 10), "oak_fence_gate[facing=north]");
    put(&mut w, (10, 0, 11), "oak_fence_gate[facing=north]");
    // Nether brick and wood do not join.
    put(&mut w, (20, 0, 0), "nether_brick_fence");
    put(&mut w, (21, 0, 0), "oak_fence");

    assert!(w.connect(None) > 0);

    let sides = |w: &World, p| ["north", "east", "south", "west"].map(|k| is(w, p, k, "true"));
    assert_eq!(sides(&w, (0, 0, 0)), [false, true, true, false]);
    assert_eq!(sides(&w, (4, 0, 4)), [true, false, false, true]);
    assert_eq!(sides(&w, (2, 0, 0)), [false, true, false, true]);
    assert_eq!(sides(&w, (0, 0, 2)), [true, false, true, false]);
    assert_eq!(sides(&w, (31, 0, 0)), [false, true, true, true]);
    assert_eq!(sides(&w, (41, 0, 0)), [true, true, true, true]);
    assert_eq!(sides(&w, (10, 0, 10)), [false, true, false, false]);
    assert_eq!(sides(&w, (20, 0, 0)), [false; 4]);
    assert_eq!(sides(&w, (21, 0, 0)), [false; 4]);
    assert_eq!(w.connect(None), 0);
}

#[test]
fn wall_up_post_and_tall_arms() {
    let mut w = World::new();
    for x in 0..=2 {
        put(&mut w, (x, 0, 0), "cobblestone_wall");
    }
    // An L corner, and a straight run with a torch on top.
    put(&mut w, (10, 0, 0), "cobblestone_wall");
    put(&mut w, (11, 0, 0), "cobblestone_wall");
    put(&mut w, (10, 0, 1), "cobblestone_wall");
    for x in 20..=22 {
        put(&mut w, (x, 0, 0), "cobblestone_wall");
    }
    put(&mut w, (21, 1, 0), "torch");
    // A run under a roof.
    for x in 30..=32 {
        put(&mut w, (x, 0, 0), "cobblestone_wall");
        put(&mut w, (x, 1, 0), "stone_bricks");
    }
    w.connect(None);

    assert!(is(&w, (1, 0, 0), "up", "false"));
    assert!(is(&w, (1, 0, 0), "east", "low") && is(&w, (1, 0, 0), "west", "low"));
    assert!(is(&w, (0, 0, 0), "up", "true") && is(&w, (2, 0, 0), "up", "true"));
    assert!(is(&w, (10, 0, 0), "up", "true"));
    assert!(is(&w, (10, 0, 0), "east", "low") && is(&w, (10, 0, 0), "south", "low"));
    assert!(is(&w, (21, 0, 0), "up", "true"));
    assert!(is(&w, (31, 0, 0), "east", "tall") && is(&w, (31, 0, 0), "west", "tall"));
    assert!(is_or(&w, (31, 0, 0), "north", "none", "none"));
    assert_eq!(w.connect(None), 0);
}

#[test]
fn panes_connect_to_glass_walls_and_iron_bars() {
    let mut w = World::new();
    put(&mut w, (0, 0, 0), "oak_planks");
    put(&mut w, (1, 0, 0), "glass_pane");
    put(&mut w, (2, 0, 0), "oak_planks");
    put(&mut w, (1, 0, -1), "glass");
    put(&mut w, (5, 0, 0), "glass_pane");
    put(&mut w, (6, 0, 0), "iron_bars");
    put(&mut w, (9, 0, 0), "glass_pane");
    w.connect(None);
    assert!(is(&w, (1, 0, 0), "west", "true") && is(&w, (1, 0, 0), "east", "true"));
    assert!(is(&w, (1, 0, 0), "north", "true"));
    assert!(is_or(&w, (1, 0, 0), "south", "false", "false"));
    assert!(is(&w, (5, 0, 0), "east", "true") && is(&w, (6, 0, 0), "west", "true"));
    assert!(is_or(&w, (9, 0, 0), "east", "false", "false"));
}

#[test]
fn hip_roof_stairs_all_orientations_and_halves() {
    for half in ["bottom", "top"] {
        let mut w = World::new();
        let stair = |facing: &str| format!("oak_stairs[facing={facing},half={half}]");
        for i in 1..4 {
            put(&mut w, (i, 0, 0), &stair("south"));
            put(&mut w, (i, 0, 4), &stair("north"));
            put(&mut w, (0, 0, i), &stair("east"));
            put(&mut w, (4, 0, i), &stair("west"));
        }
        put(&mut w, (0, 0, 0), &stair("east"));
        put(&mut w, (4, 0, 0), &stair("south"));
        put(&mut w, (4, 0, 4), &stair("west"));
        put(&mut w, (0, 0, 4), &stair("north"));
        // A concave L further away.
        put(&mut w, (20, 0, 0), &stair("north"));
        put(&mut w, (20, 0, 1), &stair("east"));
        w.connect(None);
        for corner in [(0, 0, 0), (4, 0, 0), (4, 0, 4), (0, 0, 4)] {
            assert!(is(&w, corner, "shape", "outer_right"), "{corner:?} {half}");
        }
        for edge in [(2, 0, 0), (2, 0, 4), (0, 0, 2), (4, 0, 2)] {
            assert!(is_or(&w, edge, "shape", "straight", "straight"), "{edge:?}");
        }
        assert!(is(&w, (20, 0, 0), "shape", "inner_right"), "{half}");
        assert!(is(&w, (20, 0, 0), "half", half));
        assert_eq!(w.connect(None), 0);
    }
}

/// A courtyard with no symmetry: an L-shaped roof, fences with a gate,
/// walls against a building and a pane window.
fn courtyard() -> World {
    let mut w = World::new();
    for i in 0..6 {
        put(&mut w, (i, 0, 0), "oak_fence");
        put(&mut w, (0, 0, i), "oak_fence");
    }
    put(&mut w, (3, 0, 0), "oak_fence_gate[facing=north]");
    for x in 2..=5 {
        put(&mut w, (x, 0, 9), "cobblestone_wall");
    }
    put(&mut w, (5, 1, 9), "torch");
    put(&mut w, (6, 0, 9), "stone_bricks");
    put(&mut w, (7, 0, 9), "glass_pane");
    put(&mut w, (7, 0, 10), "glass_pane");
    for i in 0..4 {
        put(&mut w, (10 + i, 0, 0), "spruce_stairs[facing=south]");
        put(&mut w, (10 + i, 0, 3), "spruce_stairs[facing=north]");
    }
    put(&mut w, (10, 0, 1), "spruce_stairs[facing=east]");
    put(&mut w, (10, 0, 2), "spruce_stairs[facing=south,half=top]");
    put(&mut w, (13, 0, 1), "spruce_stairs[facing=west]");
    put(&mut w, (11, 0, 1), "spruce_planks");
    w
}

#[test]
fn connect_commutes_with_paste_orientations() {
    let at = IVec3::new(-30, 4, 17);
    for quarter_turns in 0..4u8 {
        for mirror_x in [false, true] {
            let orient = Orient {
                quarter_turns,
                mirror_x,
                mirror_z: false,
            };
            let paste = |w: &World| {
                let t = Template::from_world(w, IVec3::ZERO).unwrap();
                let mut out = World::new();
                out.paste(&t, at, orient, PasteMode::Replace);
                out
            };
            let mut before = courtyard();
            assert!(before.connect(None) > 10);
            let connected_first = paste(&before);

            let mut pasted_first = paste(&courtyard());
            pasted_first.connect(None);

            assert_eq!(
                connected_first.fingerprint(),
                pasted_first.fingerprint(),
                "{orient:?}"
            );
            assert_eq!(pasted_first.connect(None), 0, "{orient:?}");
        }
    }
}

#[test]
fn connect_crosses_section_boundaries() {
    let ring = |w: &mut World, o: IVec3| {
        for i in 0..5 {
            for d in [(i, 0, 0), (i, 0, 4), (0, 0, i), (4, 0, i)] {
                w.set(o + IVec3::new(d.0, d.1, d.2), block("oak_fence"));
            }
        }
    };
    let (mut a, mut b) = (World::new(), World::new());
    ring(&mut a, IVec3::new(2, 0, 2));
    ring(&mut b, IVec3::new(14, 0, -2));
    a.connect(None);
    b.connect(None);
    for x in 0..5 {
        for z in 0..5 {
            let d = IVec3::new(x, 0, z);
            assert_eq!(
                a.get(IVec3::new(2, 0, 2) + d).name(),
                b.get(IVec3::new(14, 0, -2) + d).name(),
                "{d:?}"
            );
        }
    }
}

#[test]
fn connect_region_leaves_outside_untouched() {
    let mut w = World::new();
    for x in 0..=40 {
        put(&mut w, (x, 0, 0), "oak_fence");
    }
    let half = IBox::new(IVec3::new(0, 0, 0), IVec3::new(20, 0, 0));
    w.connect(Some(half));
    assert!(is(&w, (10, 0, 0), "east", "true"));
    assert!(is(&w, (20, 0, 0), "east", "true"));
    assert!(prop(&w, (30, 0, 0), "east").is_none());
    assert!(w.connect(None) > 0);
    assert!(is(&w, (30, 0, 0), "east", "true"));
}

#[test]
fn fences_ignore_blocks_that_are_not_solid_cubes() {
    let mut w = World::new();
    put(&mut w, (0, 0, 0), "oak_fence");
    for (i, other) in [
        "chest[facing=north]",
        "oak_button[face=floor]",
        "lantern",
        "red_bed",
    ]
    .iter()
    .enumerate()
    {
        let x = 10 * (i as i32 + 1);
        put(&mut w, (x, 0, 0), "oak_fence");
        put(&mut w, (x + 1, 0, 0), other);
    }
    put(&mut w, (100, 0, 0), "oak_fence");
    put(&mut w, (101, 0, 0), "stone");
    w.connect(None);
    for i in 1..=4 {
        assert!(is_or(&w, (10 * i, 0, 0), "east", "false", "false"), "{i}");
    }
    assert!(is(&w, (100, 0, 0), "east", "true"));
}

//! Fences, walls, glass panes and stairs show their neighbours in their
//! state (`north=true`, `east=low`, `shape=inner_left`). [`World::connect`]
//! reads every one of them and rewrites that state in parallel, from an
//! immutable snapshot of the sections, so threads never see each other's
//! writes and sections where nothing changes are not copied.

use crate::block::{intern_unchecked, names, BlockId};
use crate::geom::{local, section_key, IBox};
use crate::section::{Section, SIDE};
use crate::world::World;
use cantera_core::blockstate::{base_id, join, properties};
use cantera_core::model::is_full_cube;
use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// North, east, south, west: clockwise seen from above.
const DIRS: [IVec3; 4] = [
    IVec3::new(0, 0, -1),
    IVec3::new(1, 0, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(-1, 0, 0),
];
const NAMES: [&str; 4] = ["north", "east", "south", "west"];
const SHAPES: [&str; 5] = [
    "straight",
    "inner_left",
    "inner_right",
    "outer_left",
    "outer_right",
];

/// What a block means for its neighbours' connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    WoodFence,
    NetherFence,
    /// `ew`: the gate runs east-west, so it joins fences on its east and west.
    FenceGate {
        ew: bool,
    },
    Wall,
    Pane,
    /// A glass cube: panes join it, nothing else does.
    Glass,
    Stairs {
        facing: usize,
        top: bool,
    },
    /// A solid cube with a full face on every side.
    Full,
    Other,
}

fn dir_index(name: &str) -> Option<usize> {
    NAMES.iter().position(|n| *n == name)
}

/// Cubes by `shape_of` that are not solid on every face: `shape_of` already
/// gives boxes to slabs, stairs, chests, beds, buttons, lanterns and the like.
fn solid_cube(name: &str) -> bool {
    const SUFFIXES: [&str; 11] = [
        "_leaves",
        "_sign",
        "_banner",
        "_head",
        "_skull",
        "_rail",
        "_candle",
        "_coral_fan",
        "_hanging_sign",
        "_pot",
        "_candle_cake",
    ];
    const PREFIXES: [&str; 1] = ["potted_"];
    const EXACT: [&str; 52] = [
        "air",
        "cave_air",
        "void_air",
        "water",
        "lava",
        "bubble_column",
        "fire",
        "soul_fire",
        "lever",
        "redstone_wire",
        "cobweb",
        "scaffolding",
        "vine",
        "end_rod",
        "barrier",
        "light",
        "structure_void",
        "tripwire",
        "tripwire_hook",
        "string",
        "kelp",
        "kelp_plant",
        "seagrass",
        "tall_seagrass",
        "lectern",
        "hopper",
        "cauldron",
        "cake",
        "farmland",
        "dirt_path",
        "composter",
        "brewing_stand",
        "enchanting_table",
        "daylight_detector",
        "repeater",
        "comparator",
        "lightning_rod",
        "conduit",
        "grindstone",
        "stonecutter",
        "dragon_egg",
        "turtle_egg",
        "sea_pickle",
        "pointed_dripstone",
        "amethyst_cluster",
        "large_amethyst_bud",
        "medium_amethyst_bud",
        "small_amethyst_bud",
        "powder_snow",
        "bamboo",
        "chorus_plant",
        "chorus_flower",
    ];
    !EXACT.contains(&name)
        && !SUFFIXES.iter().any(|s| name.ends_with(s))
        && !PREFIXES.iter().any(|p| name.starts_with(p))
        && is_full_cube(name)
}

impl Role {
    fn of(id: &str) -> Role {
        let base = base_id(id);
        let name = base.strip_prefix("minecraft:").unwrap_or(base);
        let props = || properties(id);
        if name.ends_with("_fence_gate") {
            let facing = props().get("facing").and_then(|f| dir_index(f));
            return Role::FenceGate {
                ew: matches!(facing, Some(0 | 2)),
            };
        }
        if name == "nether_brick_fence" {
            return Role::NetherFence;
        }
        if name.ends_with("_fence") {
            return Role::WoodFence;
        }
        if name.ends_with("_wall") {
            return Role::Wall;
        }
        if name.ends_with("glass_pane") || name == "iron_bars" {
            return Role::Pane;
        }
        if name.ends_with("_stairs") {
            let p = props();
            return Role::Stairs {
                facing: p.get("facing").and_then(|f| dir_index(f)).unwrap_or(0),
                top: p.get("half").map(String::as_str) == Some("top"),
            };
        }
        if name == "glass" || name.ends_with("_stained_glass") || name == "tinted_glass" {
            return Role::Glass;
        }
        if solid_cube(name) {
            Role::Full
        } else {
            Role::Other
        }
    }

    /// Whether this block's state depends on its neighbours.
    fn connectable(self) -> bool {
        matches!(
            self,
            Role::WoodFence | Role::NetherFence | Role::Wall | Role::Pane | Role::Stairs { .. }
        )
    }
}

/// A full face towards the block that is `dir` away from it.
fn face_full(r: Role, dir: usize) -> bool {
    match r {
        Role::Full => true,
        Role::Stairs { facing, .. } => facing == (dir + 2) % 4,
        _ => false,
    }
}

fn gate_aligned(r: Role, dir: usize) -> bool {
    matches!(r, Role::FenceGate { ew } if ew == (dir % 2 == 1))
}

/// Whether `me` joins `neighbour`, which lies towards `dir`.
fn joins(me: Role, neighbour: Role, dir: usize) -> bool {
    let full = face_full(neighbour, dir);
    match me {
        Role::WoodFence => neighbour == Role::WoodFence || gate_aligned(neighbour, dir) || full,
        Role::NetherFence => neighbour == Role::NetherFence || gate_aligned(neighbour, dir) || full,
        Role::Wall => {
            matches!(neighbour, Role::Wall | Role::Pane) || gate_aligned(neighbour, dir) || full
        }
        Role::Pane => matches!(neighbour, Role::Wall | Role::Pane | Role::Glass) || full,
        _ => false,
    }
}

struct Snapshot<'a> {
    sections: &'a FxHashMap<IVec3, Arc<Section>>,
    roles: &'a [Role],
}

impl Snapshot<'_> {
    fn id(&self, p: IVec3) -> BlockId {
        self.sections
            .get(&section_key(p))
            .map_or(BlockId::AIR, |s| s.get(local(p)))
    }

    fn role(&self, p: IVec3) -> Role {
        self.roles
            .get(self.id(p).0 as usize)
            .copied()
            .unwrap_or(Role::Other)
    }

    fn joins_at(&self, p: IVec3, me: Role, dir: usize) -> bool {
        joins(me, self.role(p + DIRS[dir]), dir)
    }

    /// The state of the block at `p` as a number, see [`apply`].
    fn code(&self, p: IVec3, me: Role) -> u16 {
        match me {
            Role::WoodFence | Role::NetherFence | Role::Pane => (0..4)
                .filter(|&d| self.joins_at(p, me, d))
                .fold(0, |m, d| m | 1 << d),
            Role::Wall => {
                let above = p + IVec3::Y;
                let mut arms = [0u16; 4];
                for (d, arm) in arms.iter_mut().enumerate() {
                    if !self.joins_at(p, me, d) {
                        continue;
                    }
                    let tall = match self.role(above) {
                        Role::Full => true,
                        Role::Wall => self.joins_at(above, Role::Wall, d),
                        _ => false,
                    };
                    *arm = if tall { 2 } else { 1 };
                }
                let line = (arms[0] != 0 && arms[2] == arms[0] && arms[1] == 0 && arms[3] == 0)
                    || (arms[1] != 0 && arms[3] == arms[1] && arms[0] == 0 && arms[2] == 0);
                let up = !(line && self.id(above).is_air());
                arms.iter()
                    .enumerate()
                    .fold(u16::from(up) << 8, |c, (d, a)| c | a << (2 * d))
            }
            Role::Stairs { facing: f, top } => {
                let (left, right) = ((f + 3) % 4, (f + 1) % 4);
                let can = |q: IVec3| self.role(q) != Role::Stairs { facing: f, top };
                let stair = |q: IVec3| match self.role(q) {
                    Role::Stairs { facing, top: t } if t == top => Some(facing),
                    _ => None,
                };
                if let Some(b) = stair(p + DIRS[f]) {
                    if b == left && can(p + DIRS[right]) {
                        return 3;
                    }
                    if b == right && can(p + DIRS[left]) {
                        return 4;
                    }
                }
                if let Some(b) = stair(p - DIRS[f]) {
                    if b == left && can(p + DIRS[left]) {
                        return 1;
                    }
                    if b == right && can(p + DIRS[right]) {
                        return 2;
                    }
                }
                0
            }
            _ => 0,
        }
    }
}

/// `id` with the state of `code` written into it; `id` itself when it
/// already has that state (a missing property counts as its default).
fn apply(id: BlockId, role: Role, code: u16) -> BlockId {
    let name = id.name();
    let mut props = properties(&name);
    let mut changed = false;
    let mut put = |key: &str, value: &str, default: &str| {
        changed |= props.get(key).map_or(default, String::as_str) != value;
        props.insert(key.to_string(), value.to_string());
    };
    match role {
        Role::WoodFence | Role::NetherFence | Role::Pane => {
            for (d, key) in NAMES.iter().enumerate() {
                put(
                    key,
                    if code >> d & 1 == 1 { "true" } else { "false" },
                    "false",
                );
            }
        }
        Role::Wall => {
            for (d, key) in NAMES.iter().enumerate() {
                put(
                    key,
                    ["none", "low", "tall"][(code >> (2 * d) & 3) as usize],
                    "none",
                );
            }
            put(
                "up",
                if code >> 8 & 1 == 1 { "true" } else { "false" },
                "true",
            );
        }
        Role::Stairs { .. } => put("shape", SHAPES[code as usize], "straight"),
        _ => {}
    }
    if !changed {
        return id;
    }
    intern_unchecked(&join(base_id(&name), &props))
}

impl World {
    /// Rewrites the connection state of every fence, wall, glass pane, iron
    /// bar and stair in `region` (default: everywhere) from what is next to
    /// it, and returns how many blocks changed. Reads a snapshot, so the
    /// result does not depend on the order; calling it again changes nothing.
    pub fn connect(&mut self, region: Option<IBox>) -> u64 {
        if self.sections.is_empty() {
            return 0;
        }
        let roles: Vec<Role> = names().iter().map(|n| Role::of(n)).collect();
        let role_of = |b: BlockId| roles.get(b.0 as usize).copied().unwrap_or(Role::Other);
        let keys = region.map_or_else(|| self.section_keys(), |r| self.keys_in(r));
        let snap = Snapshot {
            sections: &self.sections,
            roles: &roles,
        };
        let batches: Vec<(IVec3, Vec<(usize, BlockId)>)> = keys
            .into_par_iter()
            .filter_map(|key| {
                let section = &snap.sections[&key];
                let any = match &**section {
                    Section::Uniform(b) => role_of(*b).connectable(),
                    Section::Paletted { palette, .. } => {
                        palette.iter().any(|b| role_of(*b).connectable())
                    }
                };
                if !any {
                    return None;
                }
                let area = IBox::of_section(key);
                let area = region.map_or(Some(area), |r| r.intersect(&area))?;
                let base = key * SIDE;
                let mut cache: FxHashMap<(BlockId, u16), BlockId> = FxHashMap::default();
                let mut diffs = Vec::new();
                for y in area.min.y..=area.max.y {
                    for z in area.min.z..=area.max.z {
                        for x in area.min.x..=area.max.x {
                            let i = Section::index(x - base.x, y - base.y, z - base.z);
                            let old = section.get(i);
                            let role = role_of(old);
                            if !role.connectable() {
                                continue;
                            }
                            let code = snap.code(IVec3::new(x, y, z), role);
                            let new = *cache
                                .entry((old, code))
                                .or_insert_with(|| apply(old, role, code));
                            if new != old {
                                diffs.push((i, new));
                            }
                        }
                    }
                }
                (!diffs.is_empty()).then_some((key, diffs))
            })
            .collect();
        let mut changed = 0;
        for (key, diffs) in batches {
            changed += diffs.len() as u64;
            self.mark_dirty(key);
            let section = Arc::make_mut(self.sections.get_mut(&key).unwrap());
            for (i, b) in diffs {
                section.set(i, b);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Pattern;
    use crate::shape::Cuboid;
    use std::io::Write;

    #[test]
    fn untouched_sections_keep_their_arc_and_stay_clean() {
        let mut w = World::new();
        let stone = Pattern::Block(BlockId::parse("stone").unwrap());
        w.fill(
            &Cuboid(IBox::new(IVec3::new(32, 0, 32), IVec3::new(47, 15, 47))),
            &stone,
        );
        let fence = BlockId::parse("oak_fence").unwrap();
        w.set(IVec3::new(1, 1, 1), fence);
        w.set(IVec3::new(2, 1, 1), fence);
        let key = IVec3::new(2, 0, 2);
        let before = Arc::as_ptr(&w.sections[&key]);
        w.take_dirty();
        assert_eq!(w.connect(None), 2);
        assert_eq!(Arc::as_ptr(&w.sections[&key]), before);
        assert_eq!(w.take_dirty(), vec![IVec3::ZERO]);
    }

    #[test]
    fn fence_does_not_join_a_baked_non_full_cube() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("client.jar");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in [
            ("version.json", r#"{"id":"test","world_version":1}"#),
            (
                "assets/minecraft/blockstates/test_block.json",
                r#"{"variants":{"":{"model":"block/test"}}}"#,
            ),
            ("assets/minecraft/models/block/test.json", "{}"),
        ] {
            zip.start_file(name, opts).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let catalog =
            cantera_core::BlockCatalog::from_client(&[path], &[], &cantera_core::NoReport).unwrap();
        cantera_core::install_catalog(catalog);

        let mut world = World::new();
        world.set(IVec3::ZERO, BlockId::parse("oak_fence").unwrap());
        world.set(IVec3::X, BlockId::parse("test_block").unwrap());
        world.connect(None);
        let fence = world.get(IVec3::ZERO).name();
        assert!(!fence.contains("east=true"), "{fence}");

        cantera_core::install_catalog(cantera_core::BlockCatalog::bundled());
    }
}

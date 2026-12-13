//! Looking at a build without a picture: a text summary an agent can reason
//! about, and a fingerprint that says whether two builds are identical.

use crate::block::BlockId;
use crate::geom::{local, IBox};
use crate::section::Section;
use crate::terrain::skip_set;
use crate::world::World;
use cantera_core::blockstate::{base_id, join, properties};
use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::Arc;

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A hash of a name that does not depend on the process (block ids do).
fn name_hash(name: &str) -> u64 {
    name.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

/// `1234567` as `1,234,567`.
fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// How a block reads in a summary: `oak_stairs`, not `minecraft:oak_stairs[...]`.
fn short(id: BlockId) -> String {
    let name = id.name();
    let base = base_id(&name);
    base.strip_prefix("minecraft:").unwrap_or(base).to_string()
}

impl World {
    /// A 64-bit hash of every block and its position, the same for the same
    /// build in any process, on any number of threads, however it was made
    /// (a uniform section equals the same cells set one by one).
    pub fn fingerprint(&self) -> u64 {
        let air = skip_set(&[]);
        let mut hashes: FxHashMap<BlockId, u64> = FxHashMap::default();
        for (b, _) in self.counts() {
            hashes.insert(b, name_hash(&b.name()));
        }
        self.sections
            .par_iter()
            .map(|(key, s)| {
                let cell = |i: usize| {
                    let b = s.get(i);
                    if air.contains(&b) {
                        0
                    } else {
                        hashes[&b]
                    }
                };
                let mut h = 0u64;
                let mut any = false;
                for i in 0..4096 {
                    let c = cell(i);
                    any |= c != 0;
                    h = splitmix64(h ^ c).wrapping_add(i as u64);
                }
                if !any {
                    return 0;
                }
                let k = (key.x as u32 as u64)
                    | (key.y as u32 as u64) << 21
                    | (key.z as u32 as u64) << 42;
                splitmix64(h ^ splitmix64(k))
            })
            .reduce(|| 0, u64::wrapping_add)
    }

    /// Per height, how many blocks of each kind (by base name) `region` holds.
    fn layer_counts(&self, region: IBox) -> (Vec<String>, BTreeMap<i32, FxHashMap<u32, u64>>) {
        let counts = self.counts();
        let mut names: Vec<String> = counts.iter().map(|(b, _)| short(*b)).collect();
        names.sort();
        names.dedup();
        let index: FxHashMap<BlockId, u32> = counts
            .iter()
            .map(|(b, _)| (*b, names.binary_search(&short(*b)).unwrap() as u32))
            .collect();
        let air = skip_set(&[]);
        let merged = self
            .keys_in(region)
            .par_iter()
            .fold(FxHashMap::<(i32, u32), u64>::default, |mut acc, &key| {
                let s = &self.sections[&key];
                let full = IBox::of_section(key);
                let inside = region.intersect(&full);
                let Some(r) = inside else { return acc };
                if let Section::Uniform(b) = &**s {
                    if let Some(&i) = index.get(b) {
                        for y in r.min.y..=r.max.y {
                            let n = (r.max.x - r.min.x + 1) as u64 * (r.max.z - r.min.z + 1) as u64;
                            *acc.entry((y, i)).or_default() += n;
                        }
                    }
                    return acc;
                }
                for y in r.min.y..=r.max.y {
                    for z in r.min.z..=r.max.z {
                        for x in r.min.x..=r.max.x {
                            let b = s.get(local(IVec3::new(x, y, z)));
                            if !air.contains(&b) {
                                *acc.entry((y, index[&b])).or_default() += 1;
                            }
                        }
                    }
                }
                acc
            })
            .reduce(FxHashMap::default, |mut a, b| {
                for (k, v) in b {
                    *a.entry(k).or_default() += v;
                }
                a
            });
        let mut by_y: BTreeMap<i32, FxHashMap<u32, u64>> = BTreeMap::new();
        for ((y, i), n) in merged {
            *by_y.entry(y).or_default().entry(i).or_default() += n;
        }
        (names, by_y)
    }

    /// A plain-text summary of `region`: size, how full it is, the main
    /// blocks and what each band of heights is made of.
    pub fn describe(&self, region: IBox, top: usize) -> String {
        let (names, by_y) = self.layer_counts(region);
        if by_y.is_empty() {
            return "empty: no blocks in this region".into();
        }
        let size = region.size();
        let total: u64 = by_y.values().flat_map(|m| m.values()).sum();
        let mut out = String::new();
        let (a, b) = (region.min, region.max);
        out += &format!(
            "Region x {}..{} ({}), y {}..{} ({}), z {}..{} ({})\n",
            a.x, b.x, size.x, a.y, b.y, size.y, a.z, b.z, size.z
        );
        let volume = region.volume().max(1);
        out += &format!(
            "{} blocks, {:.1}% of the box. {} sections in the world.\n",
            format_count(total),
            total as f64 * 100.0 / volume as f64,
            self.section_count()
        );

        let mut overall: FxHashMap<u32, u64> = FxHashMap::default();
        for m in by_y.values() {
            for (&i, &n) in m {
                *overall.entry(i).or_default() += n;
            }
        }
        out += "Main blocks:\n";
        out += &ranked(&names, &overall, total, top, "  ");

        // Bands: consecutive heights whose most used block is the same.
        let lead = |m: &FxHashMap<u32, u64>| {
            m.iter()
                .max_by_key(|(i, n)| (**n, std::cmp::Reverse(**i)))
                .map(|(i, _)| *i)
        };
        let mut bands: Vec<(i32, i32, FxHashMap<u32, u64>)> = Vec::new();
        for (&y, m) in &by_y {
            match bands.last_mut() {
                Some((_, end, acc)) if *end + 1 == y && lead(acc) == lead(m) => {
                    *end = y;
                    for (&i, &n) in m {
                        *acc.entry(i).or_default() += n;
                    }
                }
                _ => bands.push((y, y, m.clone())),
            }
        }
        out += "Layers, from the bottom:\n";
        for (lo, hi, m) in bands.iter().take(40) {
            let n: u64 = m.values().sum();
            let layers = (hi - lo + 1) as u64;
            let span = if lo == hi {
                format!("y {lo}")
            } else {
                format!("y {lo}..{hi}")
            };
            out += &format!(
                "  {span}: {}/layer, {}\n",
                format_count(n / layers),
                ranked(&names, m, n, 3, "").trim_end().replace('\n', ", ")
            );
        }
        if bands.len() > 40 {
            out += &format!("  ... and {} more bands\n", bands.len() - 40);
        }
        out
    }
}

/// The longest side, in blocks, a text slice may have.
pub const MAX_SLICE_SIDE: i32 = 128;

/// The plane a text slice cuts: `Y(2)` is the floor plan at height 2, `Z(3)`
/// and `X(4)` are elevations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceAxis {
    Y(i32),
    X(i32),
    Z(i32),
}

/// Symbols given out in order once a block has no meaningful symbol of its
/// own. No `.` (air), `v` (south) or `?` (the overflow bucket).
const POOL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuwxyz0123456789@%&$!/|";

/// The symbol a block would like: an arrow for a facing block, otherwise one
/// per common family.
fn preferred_symbol(name: &str) -> Option<char> {
    let props = properties(name);
    let base = base_id(name);
    let base = base.strip_prefix("minecraft:").unwrap_or(base);
    let open = props.get("open").map(String::as_str) == Some("true");
    let directional = base.ends_with("_stairs")
        || base.ends_with("_door")
        || base == "ladder"
        || base.ends_with("_wall_torch")
        || base.ends_with("_wall_sign")
        || base.ends_with("_bed")
        || (base.ends_with("_trapdoor") && open);
    if directional {
        match props.get("facing").map(String::as_str) {
            Some("north") => return Some('^'),
            Some("south") => return Some('v'),
            Some("west") => return Some('<'),
            Some("east") => return Some('>'),
            _ => {}
        }
    }
    Some(if base.ends_with("_slab") {
        '_'
    } else if base.ends_with("_planks") {
        '='
    } else if ["_log", "_pillar", "_fence", "_wall"]
        .iter()
        .any(|s| base.ends_with(s))
    {
        '+'
    } else if base.contains("glass") || base == "iron_bars" {
        ':'
    } else if base == "water" || base == "lava" {
        '~'
    } else if base.ends_with("torch")
        || base.ends_with("lantern")
        || base.contains("lamp")
        || base == "glowstone"
        || base == "shroomlight"
    {
        '*'
    } else if ["stone", "brick", "cobble", "deepslate"]
        .iter()
        .any(|s| base.contains(s))
    {
        '#'
    } else {
        return None;
    })
}

/// `oak_stairs[facing=north]`: the legend name, without `minecraft:`.
fn legend_name(name: &str) -> String {
    let base = base_id(name);
    let base = base.strip_prefix("minecraft:").unwrap_or(base);
    join(base, &properties(name))
}

/// `0, 5, 10...` placed over the columns they belong to, skipping a label
/// that would touch the previous one.
fn ruler(cols: &[i32]) -> String {
    let mut line: Vec<char> = vec![' '; cols.len()];
    let mut next_free = 0;
    for (i, &c) in cols.iter().enumerate() {
        if i != 0 && c % 5 != 0 {
            continue;
        }
        let label: Vec<char> = c.to_string().chars().collect();
        if i < next_free {
            continue;
        }
        let end = i + label.len();
        if line.len() < end {
            line.resize(end, ' ');
        }
        line[i..end].copy_from_slice(&label);
        next_free = end + 1;
    }
    line.into_iter().collect::<String>().trim_end().to_string()
}

impl World {
    /// A text picture of one plane of `region` (the whole build when `None`):
    /// one character per block, exact coordinates on the edges and a legend.
    /// Symbols depend on block names and counts only, so equal builds give
    /// equal text in any process.
    pub fn slice_text(&self, axis: SliceAxis, region: Option<IBox>) -> Result<String, String> {
        let Some(area) = region.or_else(|| self.bounds()) else {
            return Ok("empty: no blocks in this region".into());
        };
        let (a, b) = (area.min, area.max);
        // (plane label, column range, row range, rows go down in value?)
        let (plane, cols, rows, row_axis, desc) = match axis {
            SliceAxis::Y(y) => (format!("y={y}"), (a.x, b.x), (a.z, b.z), 'z', false),
            SliceAxis::Z(z) => (format!("z={z}"), (a.x, b.x), (a.y, b.y), 'y', true),
            SliceAxis::X(x) => (format!("x={x}"), (a.z, b.z), (a.y, b.y), 'y', true),
        };
        let col_axis = if matches!(axis, SliceAxis::X(_)) {
            'z'
        } else {
            'x'
        };
        let (width, height) = (cols.1 - cols.0 + 1, rows.1 - rows.0 + 1);
        if width > MAX_SLICE_SIDE || height > MAX_SLICE_SIDE {
            return Err(format!(
                "slice is {width}x{height} blocks (the text limit is {MAX_SLICE_SIDE}x{MAX_SLICE_SIDE}); \
                 pass region=((x1, y1, z1), (x2, y2, z2)) to inspect a part"
            ));
        }
        let span = format!(
            "{col_axis} {}..{} ({width}), {row_axis} {}..{} ({height})",
            cols.0, cols.1, rows.0, rows.1
        );

        let col_values: Vec<i32> = (cols.0..=cols.1).collect();
        let row_values: Vec<i32> = if desc {
            (rows.0..=rows.1).rev().collect()
        } else {
            (rows.0..=rows.1).collect()
        };
        let pos = |c: i32, r: i32| match axis {
            SliceAxis::Y(y) => IVec3::new(c, y, r),
            SliceAxis::Z(z) => IVec3::new(c, r, z),
            SliceAxis::X(x) => IVec3::new(x, r, c),
        };

        // Name of every non-air cell; `None` is air.
        let mut grid: Vec<Vec<Option<Arc<str>>>> = Vec::with_capacity(row_values.len());
        let mut freq: BTreeMap<Arc<str>, u64> = BTreeMap::new();
        for &r in &row_values {
            let line = col_values
                .iter()
                .map(|&c| {
                    let id = self.get(pos(c, r));
                    if id.is_air() {
                        return None;
                    }
                    let name = id.name();
                    *freq.entry(name.clone()).or_default() += 1;
                    Some(name)
                })
                .collect();
            grid.push(line);
        }
        if freq.is_empty() {
            return Ok(format!("Slice {plane} ({span}): all air"));
        }

        // The states that get a symbol: all of them unless there are more
        // than the pool can hold, then the most used.
        let mut kept: Vec<&Arc<str>> = freq.keys().collect();
        if kept.len() > POOL.len() {
            kept.sort_by(|a, b| freq[*b].cmp(&freq[*a]).then(a.cmp(b)));
            kept.truncate(POOL.len());
            kept.sort();
        }
        let mut taken: Vec<char> = Vec::new();
        let mut pool = POOL.chars();
        let mut symbols: BTreeMap<&str, char> = BTreeMap::new();
        for name in kept {
            let want = preferred_symbol(name).filter(|c| !taken.contains(c));
            let Some(c) = want.or_else(|| pool.find(|c| !taken.contains(c))) else {
                continue;
            };
            taken.push(c);
            symbols.insert(name, c);
        }
        let others = freq.len() - symbols.len();

        let direction = match axis {
            SliceAxis::Y(_) => "north (-z) up, east (+x) right",
            SliceAxis::Z(_) => "sky up, east (+x) right",
            SliceAxis::X(_) => "sky up, south (+z) right",
        };
        let labels: Vec<String> = row_values.iter().map(|r| r.to_string()).collect();
        let w = labels.iter().map(String::len).max().unwrap_or(1);
        let mut out = format!("Slice {plane} | {span} | {direction}\n");
        out += &format!("{}{}\n", " ".repeat(w + 5), ruler(&col_values));
        for (label, line) in labels.iter().zip(&grid) {
            let text: String = line
                .iter()
                .map(|cell| match cell {
                    None => '.',
                    Some(n) => symbols.get(&**n).copied().unwrap_or('?'),
                })
                .collect();
            out += &format!("{row_axis}={label:>w$} | {text}\n");
        }
        out += "Legend:\n";
        let mut entries: Vec<(&str, char)> = symbols.into_iter().collect();
        entries.sort_by(|a, b| freq[b.0].cmp(&freq[a.0]).then(a.0.cmp(b.0)));
        for (name, c) in entries {
            out += &format!("  {c} = {} ({})\n", legend_name(name), freq[name]);
        }
        if others > 0 {
            out += &format!("  ? = (+{others} more states)\n");
        }
        Ok(out)
    }
}

/// `name 40% (1,234)` for the `limit` most used blocks, one per line.
fn ranked(
    names: &[String],
    m: &FxHashMap<u32, u64>,
    total: u64,
    limit: usize,
    indent: &str,
) -> String {
    let mut rows: Vec<(&u32, &u64)> = m.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let mut out = String::new();
    for (i, n) in rows.iter().take(limit) {
        out += &format!(
            "{indent}{} {:.0}% ({})\n",
            names[**i as usize],
            **n as f64 * 100.0 / total.max(1) as f64,
            format_count(**n)
        );
    }
    if rows.len() > limit {
        let rest: u64 = rows.iter().skip(limit).map(|(_, n)| **n).sum();
        out += &format!(
            "{indent}{} other kinds ({})\n",
            rows.len() - limit,
            format_count(rest)
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Pattern;
    use crate::shape::Cuboid;

    fn block(name: &str) -> BlockId {
        BlockId::parse(name).unwrap()
    }

    fn fill(w: &mut World, a: IVec3, b: IVec3, name: &str) {
        w.fill(&Cuboid(IBox::new(a, b)), &Pattern::Block(block(name)));
    }

    #[test]
    fn fingerprints_ignore_how_a_build_was_made() {
        let mut a = World::new();
        fill(&mut a, IVec3::ZERO, IVec3::new(31, 3, 31), "stone");
        let mut b = World::new();
        for x in 0..32 {
            for y in 0..4 {
                for z in 0..32 {
                    b.set(IVec3::new(x, y, z), block("stone"));
                }
            }
        }
        assert_eq!(a.fingerprint(), b.fingerprint());
        b.set(IVec3::new(5, 2, 5), block("dirt"));
        assert_ne!(a.fingerprint(), b.fingerprint());
        b.set(IVec3::new(5, 2, 5), block("stone"));
        assert_eq!(a.fingerprint(), b.fingerprint());
        // Where it is matters, and so does the block state.
        let mut c = World::new();
        fill(&mut c, IVec3::new(1, 0, 0), IVec3::new(32, 3, 31), "stone");
        assert_ne!(a.fingerprint(), c.fingerprint());
        let (mut s1, mut s2) = (World::new(), World::new());
        s1.set(IVec3::ZERO, block("oak_stairs[facing=north]"));
        s2.set(IVec3::ZERO, block("oak_stairs[facing=south]"));
        assert_ne!(s1.fingerprint(), s2.fingerprint());
        assert_eq!(World::new().fingerprint(), 0);
        // Air written explicitly changes nothing.
        let mut d = a.clone();
        d.set(IVec3::new(100, 100, 100), BlockId::AIR);
        assert_eq!(d.fingerprint(), a.fingerprint());
    }

    #[test]
    fn describe_lists_size_blocks_and_bands() {
        let mut w = World::new();
        fill(&mut w, IVec3::ZERO, IVec3::new(19, 4, 19), "stone");
        fill(
            &mut w,
            IVec3::new(0, 5, 0),
            IVec3::new(19, 5, 19),
            "grass_block",
        );
        fill(
            &mut w,
            IVec3::new(5, 6, 5),
            IVec3::new(14, 12, 14),
            "oak_planks",
        );
        let text = w.describe(w.bounds().unwrap(), 5);
        assert!(
            text.contains("x 0..19 (20), y 0..12 (13), z 0..19 (20)"),
            "{text}"
        );
        assert!(text.contains("stone"), "{text}");
        assert!(
            text.contains("y 0..4: 400/layer, stone 100% (2,000)"),
            "{text}"
        );
        assert!(text.contains("y 5: 400/layer, grass_block"), "{text}");
        assert!(text.contains("y 6..12: 100/layer, oak_planks"), "{text}");
        assert_eq!(
            World::new().describe(IBox::new(IVec3::ZERO, IVec3::ONE), 5),
            "empty: no blocks in this region"
        );
    }

    fn room() -> World {
        let mut w = World::new();
        for x in 0..=6 {
            for z in 0..=4 {
                let edge = x == 0 || x == 6 || z == 0 || z == 4;
                if edge {
                    let corner = (x == 0 || x == 6) && (z == 0 || z == 4);
                    w.set(
                        IVec3::new(x, 1, z),
                        block(if corner { "oak_log" } else { "oak_planks" }),
                    );
                }
            }
        }
        w.set(IVec3::new(3, 1, 0), block("glass_pane"));
        w.set(
            IVec3::new(3, 1, 4),
            block("oak_door[facing=south,half=lower]"),
        );
        w.set(
            IVec3::new(1, 1, 1),
            block("stone_brick_stairs[facing=north]"),
        );
        w
    }

    #[test]
    fn slice_text_plan_shows_walls_doors_stairs_and_legend() {
        let text = room().slice_text(SliceAxis::Y(1), None).unwrap();
        assert!(
            text.starts_with(
                "Slice y=1 | x 0..6 (7), z 0..4 (5) | north (-z) up, east (+x) right\n"
            ),
            "{text}"
        );
        assert!(text.contains("z=0 | +==:==+\n"), "{text}");
        assert!(text.contains("z=1 | =^....=\n"), "{text}");
        assert!(text.contains("z=4 | +==v==+\n"), "{text}");
        assert!(text.contains("Legend:"), "{text}");
        assert!(
            text.contains("v = oak_door[facing=south,half=lower] (1)"),
            "{text}"
        );
        assert!(
            text.contains("^ = stone_brick_stairs[facing=north] (1)"),
            "{text}"
        );
        assert!(text.contains("+ = oak_log (4)"), "{text}");
        assert!(!text.contains("minecraft:"), "{text}");
    }

    #[test]
    fn slice_text_elevation_puts_top_at_first_row() {
        let mut w = World::new();
        fill(&mut w, IVec3::ZERO, IVec3::new(4, 0, 6), "stone");
        fill(&mut w, IVec3::new(0, 5, 0), IVec3::new(4, 5, 6), "stone");
        for axis in [SliceAxis::Z(3), SliceAxis::X(4)] {
            let text = w.slice_text(axis, None).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            assert!(lines[2].starts_with("y=5 |"), "{text}");
            assert!(lines[7].starts_with("y=0 |"), "{text}");
        }
    }

    #[test]
    fn slice_text_is_independent_of_intern_order() {
        let names = ["oak_planks", "birch_planks", "stone", "oak_log", "glass"];
        let (mut a, mut b) = (World::new(), World::new());
        for (i, n) in names.iter().enumerate() {
            a.set(IVec3::new(i as i32, 0, 0), block(n));
        }
        for (i, n) in names.iter().enumerate().rev() {
            b.set(IVec3::new(i as i32, 0, 0), block(n));
        }
        assert_eq!(
            a.slice_text(SliceAxis::Y(0), None),
            b.slice_text(SliceAxis::Y(0), None)
        );
    }

    #[test]
    fn slice_text_negative_coordinates_and_all_air() {
        let mut w = World::new();
        fill(
            &mut w,
            IVec3::new(-10, 0, -5),
            IVec3::new(-2, 0, 3),
            "stone",
        );
        let text = w.slice_text(SliceAxis::Y(0), None).unwrap();
        assert!(text.contains("x -10..-2 (9), z -5..3 (9)"), "{text}");
        assert!(text.contains("z=-5 | #########\n"), "{text}");
        assert!(text.contains("z= 3 | #########\n"), "{text}");
        let air = w.slice_text(SliceAxis::Y(50), None).unwrap();
        assert!(air.ends_with("all air"), "{air}");
        assert_eq!(
            World::new().slice_text(SliceAxis::Y(0), None).unwrap(),
            "empty: no blocks in this region"
        );
    }

    #[test]
    fn slice_text_rejects_oversized_region() {
        let mut w = World::new();
        w.set(IVec3::ZERO, block("stone"));
        w.set(IVec3::new(200, 0, 200), block("stone"));
        let err = w.slice_text(SliceAxis::Y(0), None).unwrap_err();
        assert!(err.contains("128x128") && err.contains("region="), "{err}");
        let part = IBox::new(IVec3::ZERO, IVec3::new(29, 0, 29));
        assert!(w.slice_text(SliceAxis::Y(0), Some(part)).is_ok());
    }

    #[test]
    fn describe_a_part_counts_only_that_part() {
        let mut w = World::new();
        fill(&mut w, IVec3::ZERO, IVec3::new(19, 4, 19), "stone");
        let part = IBox::new(IVec3::ZERO, IVec3::new(9, 1, 9));
        let text = w.describe(part, 5);
        assert!(text.contains("200 blocks"), "{text}");
    }
}

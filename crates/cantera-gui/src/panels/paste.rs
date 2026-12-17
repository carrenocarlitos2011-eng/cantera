//! The *Paste* tool: a template from a file or the selection, pasted where
//! the user clicks or scattered over a region, turned and mirrored.

use crate::world_ops::op_edit;
use cantera_world::{
    EditedWorld, IBox, IVec3, Orient, PasteMode, Result, Template, World, WorldEdit,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotatePick {
    /// Degrees: 0, 90, 180 or 270.
    Fixed(u16),
    /// A quarter turn chosen from the seed for each copy.
    Random,
    /// One quarter turn per explicit point.
    PerPoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MirrorPick {
    None,
    X,
    Z,
    Xz,
    Random,
}

#[derive(Clone)]
pub struct PasteParams {
    pub template: Arc<Template>,
    pub rotate: RotatePick,
    pub angles: Vec<u16>,
    /// `X` or `Z`; `Y` mirrors nothing.
    pub mirror: MirrorPick,
    pub mode: PasteMode,
    /// Most copies a scatter pastes.
    pub count: u32,
    /// Least distance between scattered copies.
    pub min_dist: f64,
    pub seed: u64,
}

/// Where a paste job puts the template.
#[derive(Clone, Debug)]
pub enum PasteTarget {
    At(IVec3),
    Scatter(IBox),
    Points(Vec<IVec3>),
}

/// The *Paste* tool's settings; the template is loaded or copied apart.
pub struct PasteDialog {
    pub template: Option<(String, Arc<Template>)>,
    pub rotate: RotatePick,
    pub mirror: MirrorPick,
    pub points: Vec<IVec3>,
    pub angles: Vec<u16>,
    pub mode: PasteMode,
    pub count: u32,
    pub min_dist: f64,
    pub seed: u64,
    pub error: Option<String>,
}

impl Default for PasteDialog {
    fn default() -> Self {
        PasteDialog {
            template: None,
            rotate: RotatePick::Fixed(0),
            mirror: MirrorPick::None,
            points: vec![IVec3::ZERO],
            angles: vec![0],
            mode: PasteMode::IgnoreAir,
            count: 10,
            min_dist: 8.0,
            seed: 0,
            error: None,
        }
    }
}

impl PasteDialog {
    pub fn rotate_stamp(&mut self) {
        if let Some(p) = self.params() {
            self.rotate =
                RotatePick::Fixed(u16::from((stamp_orientation(&p).quarter_turns + 1) % 4) * 90);
        }
    }

    pub fn params(&self) -> Option<PasteParams> {
        let (_, t) = self.template.as_ref()?;
        Some(PasteParams {
            template: t.clone(),
            rotate: self.rotate,
            angles: self.angles.clone(),
            mirror: self.mirror,
            mode: self.mode,
            count: self.count,
            min_dist: self.min_dist,
            seed: self.seed,
        })
    }
}

/// splitmix64, the generator `paste_many(rotate="random")` uses.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (x ^ (x >> 31)) % n
    }
}

fn orient(p: &PasteParams, rng: &mut Rng, mirror_rng: &mut Rng, index: usize) -> Orient {
    let degrees = match p.rotate {
        RotatePick::Fixed(d) => i32::from(d),
        RotatePick::Random => 90 * rng.below(4) as i32,
        RotatePick::PerPoint => i32::from(p.angles.get(index).copied().unwrap_or(0)),
    };
    let mirror = match p.mirror {
        MirrorPick::Random => [
            MirrorPick::None,
            MirrorPick::X,
            MirrorPick::Z,
            MirrorPick::Xz,
        ][mirror_rng.below(4) as usize],
        fixed => fixed,
    };
    Orient {
        mirror_x: matches!(mirror, MirrorPick::X | MirrorPick::Xz),
        mirror_z: matches!(mirror, MirrorPick::Z | MirrorPick::Xz),
        ..Orient::turned(degrees).unwrap_or(Orient::IDENTITY)
    }
}

/// One copy with the template's anchor at `at`.
pub fn paste_edit(world: &EditedWorld, at: IVec3, p: &PasteParams) -> Result<WorldEdit> {
    let o = stamp_orientation(p);
    Ok(op_edit(world, |w| Ok(w.paste(&p.template, at, o, p.mode)))?.0)
}

fn stamp_orientation(p: &PasteParams) -> Orient {
    orient(p, &mut Rng(p.seed), &mut Rng(p.seed ^ 0xA5A5_5A5A), 0)
}

pub struct PastePreview {
    at: IVec3,
    template: Arc<Template>,
    orient: Orient,
    mode: PasteMode,
}

impl PartialEq for PastePreview {
    fn eq(&self, other: &Self) -> bool {
        self.at == other.at
            && Arc::ptr_eq(&self.template, &other.template)
            && self.orient == other.orient
            && self.mode == other.mode
    }
}

impl PastePreview {
    pub fn new(at: IVec3, dialog: &PasteDialog) -> Option<Self> {
        let p = dialog.params()?;
        Some(Self {
            at,
            orient: stamp_orientation(&p),
            template: p.template,
            mode: p.mode,
        })
    }

    pub fn blocks(&self, world: &EditedWorld) -> Vec<(IVec3, cantera_world::BlockId)> {
        let mut preview = World::new();
        preview.paste(&self.template, self.at, self.orient, PasteMode::IgnoreAir);
        let mut cells = crate::view::render::ghost_blocks(&preview);
        if self.mode == PasteMode::OnlyAir {
            cells.retain(|(pos, _)| world.get(*pos).is_air());
        }
        cells
    }
}

/// Up to `count` copies on the ground of `region`, at least `min_dist`
/// apart; the same seed picks the same spots and turns.
pub fn scatter_edit(world: &EditedWorld, region: IBox, p: &PasteParams) -> Result<WorldEdit> {
    let mut rng = Rng(p.seed);
    let mut mirror_rng = Rng(p.seed ^ 0xA5A5_5A5A);
    let edit = op_edit(world, |w| {
        let spots = w.scatter(region, p.min_dist.max(1.0), p.seed, &[]);
        for (i, at) in spots.into_iter().take(p.count as usize).enumerate() {
            let o = orient(p, &mut rng, &mut mirror_rng, i);
            w.paste(&p.template, at, o, p.mode);
        }
        Ok(())
    })?;
    Ok(edit.0)
}

/// Paste at explicit points using Python's seeded rotation and mirror sequences.
pub fn paste_many_edit(
    world: &EditedWorld,
    points: &[IVec3],
    p: &PasteParams,
) -> Result<WorldEdit> {
    let mut turns = Rng(p.seed);
    let mut mirrors = Rng(p.seed ^ 0xA5A5_5A5A);
    Ok(op_edit(world, |w| {
        for (i, &point) in points.iter().enumerate() {
            w.paste(
                &p.template,
                point,
                orient(p, &mut turns, &mut mirrors, i),
                p.mode,
            );
        }
        Ok(())
    })?
    .0)
}

pub fn target_edit(world: &EditedWorld, target: PasteTarget, p: &PasteParams) -> Result<WorldEdit> {
    match target {
        PasteTarget::At(at) => paste_edit(world, at, p),
        PasteTarget::Scatter(region) => scatter_edit(world, region, p),
        PasteTarget::Points(points) => paste_many_edit(world, &points, p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::{BlockId, World, WorldChange};

    fn one_block(name: &str) -> Arc<Template> {
        let mut w = World::new();
        w.set_many(&[(IVec3::ZERO, BlockId::parse(name).unwrap())]);
        Arc::new(Template::from_world(&w, IVec3::ZERO).unwrap())
    }

    fn params(t: Arc<Template>) -> PasteParams {
        PasteParams {
            template: t,
            rotate: RotatePick::Fixed(0),
            angles: vec![],
            mirror: MirrorPick::None,
            mode: PasteMode::Replace,
            count: 5,
            min_dist: 4.0,
            seed: 1,
        }
    }

    #[test]
    fn random_turns_match_python_paste_many_sequence() {
        let mut rng = Rng(42);
        assert_eq!(
            (0..5).map(|_| rng.below(4)).collect::<Vec<_>>(),
            vec![1, 3, 2, 0, 2]
        );
    }

    #[test]
    fn per_point_angles_and_both_mirrors_match_requested_orientations() {
        let mut p = params(one_block("stone"));
        p.rotate = RotatePick::PerPoint;
        p.angles = vec![90, 270];
        p.mirror = MirrorPick::Xz;
        let mut turns = Rng(0);
        let mut mirrors = Rng(0);
        let first = orient(&p, &mut turns, &mut mirrors, 0);
        let second = orient(&p, &mut turns, &mut mirrors, 1);
        assert_eq!(first.quarter_turns, 1);
        assert_eq!(second.quarter_turns, 3);
        assert!(first.mirror_x && first.mirror_z && second.mirror_x && second.mirror_z);
    }

    #[test]
    fn paste_many_keeps_block_entities_and_undoes_them() {
        let mut source = World::new();
        source.set(IVec3::ZERO, BlockId::parse("oak_sign").unwrap());
        let nbt = cantera_world::sign(&["shop"], false, "black", false, 4000).unwrap();
        source.set_entity(IVec3::ZERO, nbt.clone());
        let template = Arc::new(Template::from_world(&source, IVec3::ZERO).unwrap());
        let params = params(template);
        let mut world = EditedWorld::new(Arc::new(World::new()));
        let points = [IVec3::new(5, 0, 0), IVec3::new(10, 0, 0)];
        let edit = paste_many_edit(&world, &points, &params).unwrap();
        let mut history = cantera_world::WorldEditStack::new(1 << 20);
        history.push(&mut world, edit);
        for p in points {
            assert_eq!(world.materialize().entity(p), Some(&nbt));
        }
        history.undo(&mut world);
        for p in points {
            assert!(world.materialize().entity(p).is_none());
        }
    }

    fn placed(e: &WorldEdit) -> Vec<(IVec3, BlockId)> {
        let mut out: Vec<_> = e
            .changes
            .iter()
            .filter_map(|c| match c {
                WorldChange::Cell { pos, after, .. } => Some((*pos, *after)),
                WorldChange::Box { .. } | WorldChange::Entity { .. } => None,
            })
            .collect();
        out.sort_by_key(|c| (c.0.x, c.0.y, c.0.z));
        out
    }

    #[test]
    fn paste_rotate_90_turns_stairs() {
        let world = EditedWorld::new(Arc::new(World::new()));
        let mut p = params(one_block("oak_stairs[facing=north,half=bottom]"));
        let at = IVec3::new(5, 5, 5);
        let name = |p: &PasteParams| {
            let cells = placed(&paste_edit(&world, at, p).unwrap());
            assert_eq!(cells.len(), 1);
            assert_eq!(cells[0].0, at);
            cells[0].1.name().to_string()
        };
        assert!(name(&p).contains("facing=north"));
        p.rotate = RotatePick::Fixed(90);
        assert!(name(&p).contains("facing=east"), "{}", name(&p));
        p.rotate = RotatePick::Fixed(0);
        p.mirror = MirrorPick::Z;
        assert!(name(&p).contains("facing=south"), "{}", name(&p));
    }

    #[test]
    fn scatter_same_seed_same_spots() {
        let stone = BlockId::parse("stone").unwrap();
        let mut ground = World::new();
        let floor: Vec<_> = (0..32)
            .flat_map(|x| (0..32).map(move |z| (IVec3::new(x, 0, z), stone)))
            .collect();
        ground.set_many(&floor);
        let world = EditedWorld::new(Arc::new(ground));
        let region = IBox::new(IVec3::ZERO, IVec3::new(31, 4, 31));
        let mut p = params(one_block("oak_log"));
        p.rotate = RotatePick::Random;
        let run = |p: &PasteParams| placed(&scatter_edit(&world, region, p).unwrap());
        let (a, b) = (run(&p), run(&p));
        assert_eq!(a, b);
        assert_eq!(a.len(), 5, "count caps the copies");
        assert!(a.iter().all(|c| c.0.y == 1), "on top of the ground");
        p.seed = 2;
        assert_ne!(run(&p), a);
    }
}

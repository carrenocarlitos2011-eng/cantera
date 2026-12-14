//! The *Paste* tool: a template from a file or the selection, pasted where
//! the user clicks or scattered over a region, turned and mirrored.

use crate::world_ops::op_edit;
use cantera_world::{
    Axis, EditedWorld, IBox, IVec3, Orient, PasteMode, Result, Template, WorldEdit,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotatePick {
    /// Degrees: 0, 90, 180 or 270.
    Fixed(u16),
    /// A quarter turn chosen from the seed for each copy.
    Random,
}

#[derive(Clone)]
pub struct PasteParams {
    pub template: Arc<Template>,
    pub rotate: RotatePick,
    /// `X` or `Z`; `Y` mirrors nothing.
    pub mirror: Option<Axis>,
    pub mode: PasteMode,
    /// Most copies a scatter pastes.
    pub count: u32,
    /// Least distance between scattered copies.
    pub min_dist: f64,
    pub seed: u64,
}

/// Where a paste job puts the template.
#[derive(Clone, Copy, Debug)]
pub enum PasteTarget {
    At(IVec3),
    Scatter(IBox),
}

/// The *Paste* tool's settings; the template is loaded or copied apart.
pub struct PasteDialog {
    pub template: Option<(String, Arc<Template>)>,
    pub rotate: RotatePick,
    pub mirror: Option<Axis>,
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
            mirror: None,
            mode: PasteMode::IgnoreAir,
            count: 10,
            min_dist: 8.0,
            seed: 0,
            error: None,
        }
    }
}

impl PasteDialog {
    pub fn params(&self) -> Option<PasteParams> {
        let (_, t) = self.template.as_ref()?;
        Some(PasteParams {
            template: t.clone(),
            rotate: self.rotate,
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

fn orient(p: &PasteParams, rng: &mut Rng) -> Orient {
    let degrees = match p.rotate {
        RotatePick::Fixed(d) => i32::from(d),
        RotatePick::Random => 90 * rng.below(4) as i32,
    };
    Orient {
        mirror_x: p.mirror == Some(Axis::X),
        mirror_z: p.mirror == Some(Axis::Z),
        ..Orient::turned(degrees).unwrap_or(Orient::IDENTITY)
    }
}

/// One copy with the template's anchor at `at`.
pub fn paste_edit(world: &EditedWorld, at: IVec3, p: &PasteParams) -> Result<WorldEdit> {
    let o = orient(p, &mut Rng(p.seed));
    Ok(op_edit(world, |w| Ok(w.paste(&p.template, at, o, p.mode)))?.0)
}

/// Up to `count` copies on the ground of `region`, at least `min_dist`
/// apart; the same seed picks the same spots and turns.
pub fn scatter_edit(world: &EditedWorld, region: IBox, p: &PasteParams) -> Result<WorldEdit> {
    let mut rng = Rng(p.seed);
    let edit = op_edit(world, |w| {
        let spots = w.scatter(region, p.min_dist.max(1.0), p.seed, &[]);
        for at in spots.into_iter().take(p.count as usize) {
            let o = orient(p, &mut rng);
            w.paste(&p.template, at, o, p.mode);
        }
        Ok(())
    })?;
    Ok(edit.0)
}

pub fn target_edit(world: &EditedWorld, target: PasteTarget, p: &PasteParams) -> Result<WorldEdit> {
    match target {
        PasteTarget::At(at) => paste_edit(world, at, p),
        PasteTarget::Scatter(region) => scatter_edit(world, region, p),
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
            mirror: None,
            mode: PasteMode::Replace,
            count: 5,
            min_dist: 4.0,
            seed: 1,
        }
    }

    fn placed(e: &WorldEdit) -> Vec<(IVec3, BlockId)> {
        let mut out: Vec<_> = e
            .changes
            .iter()
            .filter_map(|c| match c {
                WorldChange::Cell { pos, after, .. } => Some((*pos, *after)),
                WorldChange::Box { .. } => None,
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
        p.mirror = Some(Axis::Z);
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

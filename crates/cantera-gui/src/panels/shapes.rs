//! The *Shape…* window: solids, roofs and arches built from the selection.

use crate::panels::pattern::PatternEditor;
use crate::tools::Selection;
use crate::world_ops::op_edit;
use cantera_world::{
    dome, spline, Axis, Cuboid, CurveKind, Cylinder, DVec3, EditedWorld, Ellipsoid, IBox, IVec3,
    Pattern, Result, RoofKind, Shape, Torus, World, WorldEdit,
};

#[derive(Clone, Debug, PartialEq)]
pub enum ShapeKind {
    Box {
        hollow: bool,
    },
    Sphere,
    Cylinder {
        axis: Axis,
    },
    Dome {
        hollow: bool,
    },
    Torus {
        minor: f64,
        axis: Axis,
    },
    Roof {
        kind: RoofKind,
        stairs: String,
        slab: String,
        full: Option<String>,
    },
    Arch {
        rise: i32,
        thickness: i32,
    },
    Sweep {
        points: Vec<IVec3>,
        radius: f64,
        curve: CurveKind,
        spacing: f64,
    },
}

impl ShapeKind {
    /// One of each kind with its starting values, in menu order.
    pub fn all() -> [ShapeKind; 8] {
        [
            ShapeKind::Box { hollow: false },
            ShapeKind::Sphere,
            ShapeKind::Cylinder { axis: Axis::Y },
            ShapeKind::Dome { hollow: true },
            ShapeKind::Torus {
                minor: 1.0,
                axis: Axis::Y,
            },
            ShapeKind::Roof {
                kind: RoofKind::Gable,
                stairs: "oak_stairs".into(),
                slab: "oak_slab".into(),
                full: None,
            },
            ShapeKind::Arch {
                rise: 3,
                thickness: 1,
            },
            ShapeKind::Sweep {
                points: vec![IVec3::ZERO, IVec3::ONE],
                radius: 1.0,
                curve: CurveKind::CatmullRom,
                spacing: 1.0,
            },
        ]
    }

    pub fn same_kind(&self, other: &ShapeKind) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// The *Shape…* window's state.
pub struct ShapeDialog {
    pub kind: ShapeKind,
    pub pattern: PatternEditor,
    /// The last refusal, shown in the window.
    pub error: Option<String>,
}

impl ShapeDialog {
    pub fn new(active: Option<&str>) -> Self {
        ShapeDialog {
            kind: ShapeKind::Box { hollow: false },
            pattern: PatternEditor::new(active),
            error: None,
        }
    }

    pub fn material(&self) -> Result<Pattern> {
        if matches!(self.kind, ShapeKind::Roof { .. }) {
            Ok(Pattern::Block(cantera_world::BlockId::AIR))
        } else {
            self.pattern.to_pattern()
        }
    }
}

/// The box the shape may touch, outlined while the window is open: the
/// selection, plus the slopes over a roof and the curve over an arch.
pub fn preview_box(sel: Selection, kind: &ShapeKind) -> (IVec3, IVec3) {
    if let ShapeKind::Sweep {
        points,
        radius,
        curve,
        ..
    } = kind
    {
        if let Some(first) = points.first() {
            let (lo, hi) = points
                .iter()
                .copied()
                .fold((*first, *first), |(lo, hi), p| (lo.min(p), hi.max(p)));
            let r = radius.floor().clamp(0.0, 32.0) as i32;
            // Catmull–Rom can overshoot the control-point bounds. Half the
            // span is a conservative bound for its cubic interpolation.
            let extra = if *curve == CurveKind::CatmullRom {
                let span = hi.as_i64vec3() - lo.as_i64vec3();
                (span / 2)
                    .min(glam::I64Vec3::splat(i32::MAX as i64))
                    .as_ivec3()
            } else {
                IVec3::ZERO
            };
            let pad = extra.saturating_add(IVec3::splat(r));
            return (lo.saturating_sub(pad), hi.saturating_add(pad));
        }
    }
    let (lo, mut hi) = (sel.min(), sel.max());
    match kind {
        ShapeKind::Roof { .. } => {
            let size = hi - lo + IVec3::ONE;
            hi.y = lo.y + (size.x.min(size.z) - 1) / 2;
        }
        ShapeKind::Arch { rise, thickness } => hi.y = sel.a.y + rise + thickness - 1,
        _ => {}
    }
    (lo, hi.max(lo))
}

/// A shape cut to the selection box, so rounding never spills outside it.
struct Clip<S> {
    inner: S,
    area: IBox,
}

impl<S: Shape> Shape for Clip<S> {
    fn bounds(&self) -> IBox {
        self.inner
            .bounds()
            .intersect(&self.area)
            .unwrap_or(self.area)
    }

    fn contains(&self, p: IVec3) -> bool {
        self.area.contains(p) && self.inner.contains(p)
    }
}

fn along(v: IVec3, axis: Axis) -> i32 {
    match axis {
        Axis::X => v.x,
        Axis::Y => v.y,
        Axis::Z => v.z,
    }
}

/// The two sides of `size` across `axis`, smallest first.
fn across(size: IVec3, axis: Axis) -> i32 {
    let u = axis.unit();
    let rest = size * (IVec3::ONE - u) + IVec3::splat(i32::MAX) * u;
    rest.min_element()
}

/// Builds `kind` in `sel` with `pat` (roofs use their own stairs and slab).
/// Round shapes take their radius from half the smallest side.
pub fn shape_edit(
    world: &EditedWorld,
    sel: Selection,
    kind: &ShapeKind,
    pat: &Pattern,
) -> Result<WorldEdit> {
    Ok(op_edit(world, |w| build_shape(w, sel, kind, pat))?.0)
}

pub fn shape_preview(sel: Selection, dialog: &ShapeDialog) -> Result<World> {
    let mut preview = World::new();
    let pat = dialog.material()?;
    build_shape(&mut preview, sel, &dialog.kind, &pat)?;
    Ok(preview)
}

fn build_shape(w: &mut World, sel: Selection, kind: &ShapeKind, pat: &Pattern) -> Result<()> {
    let (lo, hi) = (sel.min(), sel.max());
    let area = IBox::new(lo, hi);
    let size = hi - lo + IVec3::ONE;
    let mid = (lo + hi) / 2;
    match kind {
        ShapeKind::Box { hollow: false } => w.fill(&Cuboid(area), pat),
        ShapeKind::Box { hollow: true } => w.fill_hollow(area, pat),
        ShapeKind::Sphere => {
            let ball = Ellipsoid {
                center: (lo + hi + IVec3::ONE).as_dvec3() / 2.0,
                radii: DVec3::splat(size.min_element() as f64 / 2.0),
            };
            w.fill(&Clip { inner: ball, area }, pat)
        }
        ShapeKind::Cylinder { axis } => {
            let u = axis.unit();
            let base = mid * (IVec3::ONE - u) + lo * u;
            let column = Cylinder {
                base,
                axis: *axis,
                radius: across(size, *axis) as f64 / 2.0,
                length: along(size, *axis),
            };
            w.fill(
                &Clip {
                    inner: column,
                    area,
                },
                pat,
            )
        }
        ShapeKind::Dome { hollow } => {
            let center = IVec3::new(mid.x, lo.y, mid.z);
            let radius = (size.x.min(size.z) as f64 / 2.0).min(size.y as f64);
            w.fill(
                &Clip {
                    inner: dome(center, radius, *hollow),
                    area,
                },
                pat,
            )
        }
        ShapeKind::Torus { minor, axis } => {
            let ring = Torus {
                center: mid,
                major: (across(size, *axis) as f64 / 2.0 - minor).max(0.0),
                minor: minor.max(0.5),
                axis: *axis,
            };
            w.fill(&Clip { inner: ring, area }, pat)
        }
        ShapeKind::Roof {
            kind,
            stairs,
            slab,
            full,
        } => {
            w.roof(area, *kind, stairs, slab, full.as_deref())?;
        }
        ShapeKind::Arch { rise, thickness } => w.arch(sel.a, sel.b, *rise, *thickness, pat)?,
        ShapeKind::Sweep {
            points,
            radius,
            curve,
            spacing,
        } => {
            let controls: Vec<_> = points.iter().map(|p| p.as_dvec3()).collect();
            let path = spline(&controls, *curve, *spacing)?;
            if path.len() > 5_000_000 {
                return Err(cantera_world::CanteraError::InvalidArgument(
                    "the curve has more than 5000000 samples; increase spacing".into(),
                ));
            }
            w.sweep(&path, *radius, pat)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::{BlockId, World, WorldChange};
    use std::sync::Arc;

    fn empty() -> EditedWorld {
        EditedWorld::new(Arc::new(World::new()))
    }

    #[test]
    fn sweep_uses_points_and_undoes_in_one_step() {
        let mut world = empty();
        let kind = ShapeKind::Sweep {
            points: vec![IVec3::ZERO, IVec3::new(5, 0, 0)],
            radius: 0.0,
            curve: CurveKind::CatmullRom,
            spacing: 1.0,
        };
        let pat = cantera_world::Pattern::Block(BlockId::parse("stone").unwrap());
        let edit = shape_edit(&world, sel([0, 0, 0], [1, 1, 1]), &kind, &pat).unwrap();
        let mut stack = cantera_world::WorldEditStack::new(1 << 20);
        stack.push(&mut world, edit);
        assert_eq!(
            world.get(IVec3::new(5, 0, 0)),
            BlockId::parse("stone").unwrap()
        );
        stack.undo(&mut world);
        assert!(world.get(IVec3::new(5, 0, 0)).is_air());
    }

    /// Every cell the edit sets, with its new block.
    fn placed(edit: &WorldEdit) -> Vec<(IVec3, BlockId)> {
        let mut out = Vec::new();
        for c in &edit.changes {
            match c {
                WorldChange::Entity { .. } => {}
                WorldChange::Cell { pos, after, .. } => out.push((*pos, *after)),
                WorldChange::Box { region, after, .. } => {
                    for x in region.min.x..=region.max.x {
                        for y in region.min.y..=region.max.y {
                            for z in region.min.z..=region.max.z {
                                out.push((IVec3::new(x, y, z), *after));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn stone() -> Pattern {
        Pattern::Block(BlockId::parse("stone").unwrap())
    }

    fn sel(a: [i32; 3], b: [i32; 3]) -> Selection {
        Selection {
            a: IVec3::from(a),
            b: IVec3::from(b),
        }
    }

    #[test]
    fn sphere_fills_inside_selection() {
        let s = sel([0, 0, 0], [6, 6, 6]);
        let edit = shape_edit(&empty(), s, &ShapeKind::Sphere, &stone()).unwrap();
        let area = IBox::new(s.min(), s.max());
        let cells = placed(&edit);
        assert!(cells.len() > 50);
        assert!(cells.iter().all(|c| area.contains(c.0)));
        // A ball, not the box: the corners stay empty.
        assert!(cells.iter().all(|c| c.0 != IVec3::ZERO));
    }

    #[test]
    fn round_shapes_stay_in_even_selections() {
        let s = sel([0, 0, 0], [5, 3, 7]);
        let area = IBox::new(s.min(), s.max());
        for kind in [
            ShapeKind::Cylinder { axis: Axis::Y },
            ShapeKind::Dome { hollow: true },
            ShapeKind::Torus {
                minor: 1.0,
                axis: Axis::Y,
            },
        ] {
            let edit = shape_edit(&empty(), s, &kind, &stone()).unwrap();
            let cells = placed(&edit);
            assert!(!cells.is_empty(), "{kind:?}");
            assert!(cells.iter().all(|c| area.contains(c.0)), "{kind:?}");
        }
    }

    #[test]
    fn roof_gable_uses_stairs_facing() {
        let kind = ShapeKind::Roof {
            kind: RoofKind::Gable,
            stairs: "oak_stairs".into(),
            slab: "oak_slab".into(),
            full: None,
        };
        let edit = shape_edit(&empty(), sel([0, 10, 0], [4, 10, 4]), &kind, &stone()).unwrap();
        let names: Vec<String> = placed(&edit)
            .iter()
            .map(|c| c.1.name().to_string())
            .collect();
        assert!(
            names.iter().any(|n| n.contains("oak_stairs[facing=north")),
            "{names:?}"
        );
        assert!(
            names.iter().any(|n| n.contains("oak_stairs[facing=south")),
            "{names:?}"
        );
    }

    #[test]
    fn arch_needs_same_height() {
        let kind = ShapeKind::Arch {
            rise: 3,
            thickness: 1,
        };
        let err = shape_edit(&empty(), sel([0, 0, 0], [6, 2, 0]), &kind, &stone()).unwrap_err();
        assert!(err.to_string().contains("same height"), "{err}");
        let ok = shape_edit(&empty(), sel([0, 0, 0], [6, 0, 0]), &kind, &stone()).unwrap();
        assert!(!ok.changes.is_empty());
    }

    #[test]
    fn preview_covers_roof_slopes() {
        let roof = &ShapeKind::all()[5];
        let (lo, hi) = preview_box(sel([0, 10, 0], [4, 10, 6]), roof);
        let edit = shape_edit(&empty(), sel([0, 10, 0], [4, 10, 6]), roof, &stone()).unwrap();
        let area = IBox::new(lo, hi);
        assert!(placed(&edit).iter().all(|c| area.contains(c.0)));
    }

    #[test]
    fn tiny_selection_is_error_not_panic() {
        let one = sel([3, 3, 3], [3, 3, 3]);
        for kind in [
            ShapeKind::Dome { hollow: true },
            ShapeKind::Dome { hollow: false },
            ShapeKind::Sphere,
            ShapeKind::Cylinder { axis: Axis::X },
            ShapeKind::Torus {
                minor: 2.0,
                axis: Axis::Z,
            },
            ShapeKind::Box { hollow: true },
            ShapeKind::Arch {
                rise: 2,
                thickness: 1,
            },
            ShapeKind::Roof {
                kind: RoofKind::Hip,
                stairs: "oak_stairs".into(),
                slab: "oak_slab".into(),
                full: Some("oak_planks".into()),
            },
            ShapeKind::Roof {
                kind: RoofKind::Cone,
                stairs: "oak_stairs".into(),
                slab: "oak_slab".into(),
                full: None,
            },
        ] {
            let _ = shape_edit(&empty(), one, &kind, &stone());
        }
    }
}

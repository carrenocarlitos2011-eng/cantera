//! The *Inspect* tab: `World::describe` and `World::slice_text` as text.

use cantera_world::{IBox, IVec3, SliceAxis, World};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SliceAxisPick {
    Y,
    X,
    Z,
}

impl SliceAxisPick {
    pub fn at(self, value: i32) -> SliceAxis {
        match self {
            SliceAxisPick::Y => SliceAxis::Y(value),
            SliceAxisPick::X => SliceAxis::X(value),
            SliceAxisPick::Z => SliceAxis::Z(value),
        }
    }

    /// The coordinate of `p` along this axis.
    pub fn of(self, p: IVec3) -> i32 {
        match self {
            SliceAxisPick::Y => p.y,
            SliceAxisPick::X => p.x,
            SliceAxisPick::Z => p.z,
        }
    }
}

pub enum InspectPick {
    Describe,
    Slice(SliceAxis),
}

pub struct InspectPanel {
    pub axis: SliceAxisPick,
    pub value: i32,
    pub text: String,
    /// `text` is a `slice_text` error (shown as a warning).
    pub is_error: bool,
}

impl Default for InspectPanel {
    fn default() -> Self {
        InspectPanel {
            axis: SliceAxisPick::Y,
            value: 0,
            text: String::new(),
            is_error: false,
        }
    }
}

/// What the agents see with `describe(region, top=10)` or `slice_text`,
/// `region` defaulting to every block built. Errors come back as text.
pub fn inspect_text(
    world: &World,
    pick: InspectPick,
    region: Option<IBox>,
) -> Result<String, String> {
    match pick {
        InspectPick::Describe => match region.or_else(|| world.bounds()) {
            Some(b) => Ok(world.describe(b, 10)),
            None => Ok("empty: nothing built yet".into()),
        },
        InspectPick::Slice(axis) => world.slice_text(axis, region),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantera_world::BlockId;

    fn bricks() -> World {
        let mut w = World::new();
        let stone = BlockId::parse("stone_bricks").unwrap();
        for x in 0..4 {
            for y in 0..3 {
                for z in 0..4 {
                    w.set(IVec3::new(x, y, z), stone);
                }
            }
        }
        w.set(IVec3::new(1, 3, 1), BlockId::parse("oak_planks").unwrap());
        w
    }

    #[test]
    fn describe_mentions_main_block() {
        let text = inspect_text(&bricks(), InspectPick::Describe, None).unwrap();
        assert!(text.contains("stone_bricks"), "{text}");
        let empty = inspect_text(&World::new(), InspectPick::Describe, None).unwrap();
        assert!(empty.starts_with("empty"));
    }

    #[test]
    fn slice_text_matches_python() {
        // `World.slice_text(y=3)` in Python is `slice_text(Y(3), None)`.
        let w = bricks();
        let pick = SliceAxisPick::Y;
        let got = inspect_text(&w, InspectPick::Slice(pick.at(3)), None).unwrap();
        assert_eq!(got, w.slice_text(SliceAxis::Y(3), None).unwrap());
        assert!(got.starts_with("Slice y=3"), "{got}");
    }

    #[test]
    fn slice_too_big_is_message() {
        let mut w = World::new();
        let stone = BlockId::parse("stone").unwrap();
        w.set(IVec3::ZERO, stone);
        w.set(IVec3::new(199, 0, 199), stone);
        let err = inspect_text(&w, InspectPick::Slice(SliceAxis::Y(0)), None).unwrap_err();
        assert!(!err.is_empty());
    }
}

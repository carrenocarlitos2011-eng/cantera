//! The block pattern shapes are filled with: one block, or a weighted mix.

use cantera_world::{mix, BlockId, CanteraError, Pattern, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternEditor {
    /// Block name and weight.
    pub entries: Vec<(String, u32)>,
    pub seed: u64,
}

impl PatternEditor {
    /// One entry with the active block, if there is one.
    pub fn new(active: Option<&str>) -> Self {
        PatternEditor {
            entries: active.map(|b| (b.to_owned(), 1)).into_iter().collect(),
            seed: 0,
        }
    }

    /// One block gives a plain pattern, several a mix; a bad name is an
    /// error that suggests the closest block.
    pub fn to_pattern(&self) -> Result<Pattern> {
        let entries = self
            .entries
            .iter()
            .map(|(name, w)| Ok((BlockId::parse(name.trim())?, *w)))
            .collect::<Result<Vec<_>>>()?;
        match entries.as_slice() {
            [] => Err(CanteraError::InvalidPattern(
                "the pattern needs at least one block".into(),
            )),
            [(b, w)] if *w > 0 => Ok(Pattern::Block(*b)),
            _ => mix(&entries, self.seed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_block_is_plain_several_mix() {
        let p = PatternEditor::new(Some("stone")).to_pattern().unwrap();
        assert!(matches!(p, Pattern::Block(_)));
        let e = PatternEditor {
            entries: vec![("stone".into(), 3), ("andesite".into(), 1)],
            seed: 4,
        };
        assert!(matches!(
            e.to_pattern().unwrap(),
            Pattern::Mix { seed: 4, .. }
        ));
        assert!(PatternEditor::new(None).to_pattern().is_err());
    }

    #[test]
    fn unknown_block_in_mix_suggests_name() {
        let e = PatternEditor {
            entries: vec![("stone".into(), 1), ("stone_brik".into(), 2)],
            seed: 0,
        };
        let err = e.to_pattern().unwrap_err().to_string();
        assert!(err.contains("stone_bricks"), "{err}");
    }
}

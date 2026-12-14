//! The *Check* tab: options of `World::check` and its last report.

use cantera_world::{CheckOptions, CheckReport};

pub struct CheckPanel {
    pub floating: bool,
    pub gameplay: bool,
    /// Most issues listed per kind.
    pub limit: usize,
    /// Check the selection only (else the whole build).
    pub only_selection: bool,
    pub show_marks: bool,
    pub report: Option<CheckReport>,
    /// `Project::revision` the report was made from.
    pub revision: u64,
}

impl Default for CheckPanel {
    fn default() -> Self {
        CheckPanel {
            floating: true,
            gameplay: false,
            limit: 50,
            only_selection: false,
            show_marks: true,
            report: None,
            revision: 0,
        }
    }
}

impl CheckPanel {
    pub fn options(&self, data_version: i32) -> CheckOptions {
        CheckOptions {
            floating: self.floating,
            ground: None,
            gameplay: self.gameplay,
            limit: self.limit.clamp(1, 1000),
            data_version,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_follow_the_panel() {
        let p = CheckPanel {
            gameplay: true,
            limit: 5000,
            ..CheckPanel::default()
        };
        let o = p.options(3700);
        assert!(o.floating && o.gameplay);
        assert_eq!((o.limit, o.data_version), (1000, 3700));
    }
}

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
    pending_revision: Option<u64>,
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
            pending_revision: None,
        }
    }
}

impl CheckPanel {
    /// Remember the snapshot being checked without changing the last report.
    pub fn begin(&mut self, revision: u64) {
        self.pending_revision = Some(revision);
    }

    /// Accept a result only while the checked snapshot is still current.
    pub fn complete(&mut self, report: CheckReport, revision: u64) -> bool {
        if self.pending_revision.take() != Some(revision) {
            return false;
        }
        self.revision = revision;
        self.report = Some(report);
        true
    }

    pub fn current_report(&self, revision: u64) -> Option<&CheckReport> {
        self.report.as_ref().filter(|_| self.revision == revision)
    }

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

    #[test]
    fn changed_world_discards_check_result() {
        let mut panel = CheckPanel::default();
        panel.begin(4);
        assert!(!panel.complete(CheckReport::default(), 5));
        assert!(panel.report.is_none());
        panel.begin(5);
        assert!(panel.complete(CheckReport::default(), 5));
        assert_eq!(panel.revision, 5);
        panel.begin(6);
        assert_eq!(
            panel.revision, 5,
            "starting a job must not relabel the old report"
        );
        assert!(panel.current_report(6).is_none());
        assert!(!panel.complete(CheckReport::default(), 7));
        assert_eq!(panel.revision, 5);
    }
}

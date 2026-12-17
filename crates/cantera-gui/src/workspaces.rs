//! Panel layout, 35% side-panel cap, Zen mode and Workspace presets.

use crate::i18n::Strings;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelLayout {
    pub left_open: bool,
    pub right_open: bool,
    pub bottom_open: bool,
    pub left_width: f32,
    pub right_width: f32,
    pub bottom_height: f32,
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            left_open: true,
            right_open: true,
            bottom_open: false,
            left_width: 260.0,
            right_width: 260.0,
            bottom_height: 160.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspacePreset {
    #[default]
    Conversion3D,
    Building,
    ScriptingAi,
    Presentation,
}

impl WorkspacePreset {
    pub const ALL: [WorkspacePreset; 4] = [
        WorkspacePreset::Conversion3D,
        WorkspacePreset::Building,
        WorkspacePreset::ScriptingAi,
        WorkspacePreset::Presentation,
    ];

    pub fn default_layout(self) -> PanelLayout {
        match self {
            WorkspacePreset::Conversion3D => PanelLayout {
                left_open: true,
                right_open: true,
                bottom_open: false,
                left_width: 270.0,
                right_width: 260.0,
                bottom_height: 160.0,
            },
            WorkspacePreset::Building => PanelLayout {
                left_open: false,
                right_open: true,
                bottom_open: false,
                left_width: 240.0,
                right_width: 250.0,
                bottom_height: 150.0,
            },
            WorkspacePreset::ScriptingAi => PanelLayout {
                left_open: true,
                right_open: false,
                bottom_open: true,
                left_width: 240.0,
                right_width: 240.0,
                bottom_height: 200.0,
            },
            WorkspacePreset::Presentation => PanelLayout {
                left_open: false,
                right_open: false,
                bottom_open: false,
                left_width: 240.0,
                right_width: 240.0,
                bottom_height: 150.0,
            },
        }
    }

    pub fn label(self, s: &Strings) -> &'static str {
        match self {
            WorkspacePreset::Conversion3D => s.ws_conversion,
            WorkspacePreset::Building => s.ws_building,
            WorkspacePreset::ScriptingAi => s.ws_scripting_ai,
            WorkspacePreset::Presentation => s.ws_presentation,
        }
    }
}

/// Side panels are capped at 35% of the window width (with a 220 px floor for tiny windows).
pub fn max_side_panel_width(window_width: f32) -> f32 {
    (window_width * 0.35).max(220.0)
}

/// Ephemeral Zen-mode state: hides all 3 panels at once and restores their
/// exact open/closed state when exited.
#[derive(Debug, Clone, Default)]
pub struct ZenState {
    pub active: bool,
    saved: Option<(bool, bool, bool)>,
}

impl ZenState {
    pub fn toggle(&mut self, layout: &mut PanelLayout) {
        if self.active {
            if let Some((l, r, b)) = self.saved.take() {
                layout.left_open = l;
                layout.right_open = r;
                layout.bottom_open = b;
            }
            self.active = false;
        } else {
            self.saved = Some((layout.left_open, layout.right_open, layout.bottom_open));
            layout.left_open = false;
            layout.right_open = false;
            layout.bottom_open = false;
            self.active = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_width_caps_at_35_percent() {
        assert!((max_side_panel_width(1200.0) - 420.0).abs() < 0.01);
        assert!((max_side_panel_width(900.0) - 315.0).abs() < 0.01);
        assert!((max_side_panel_width(400.0) - 220.0).abs() < 0.01);
    }

    #[test]
    fn zen_toggle_restores_previous_panel_states() {
        let mut layout = PanelLayout {
            left_open: true,
            right_open: true,
            bottom_open: false,
            ..PanelLayout::default()
        };
        let mut zen = ZenState::default();
        zen.toggle(&mut layout);
        assert!(zen.active);
        assert!(!layout.left_open && !layout.right_open && !layout.bottom_open);

        zen.toggle(&mut layout);
        assert!(!zen.active);
        assert!(layout.left_open);
        assert!(layout.right_open);
        assert!(!layout.bottom_open);
    }

    #[test]
    fn workspace_presets_configure_expected_panels() {
        let conv = WorkspacePreset::Conversion3D.default_layout();
        assert!(conv.left_open && conv.right_open && !conv.bottom_open);
        let bld = WorkspacePreset::Building.default_layout();
        assert!(!bld.left_open && bld.right_open && !bld.bottom_open);
        let scr = WorkspacePreset::ScriptingAi.default_layout();
        assert!(scr.left_open && !scr.right_open && scr.bottom_open);
        let pres = WorkspacePreset::Presentation.default_layout();
        assert!(!pres.left_open && !pres.right_open && !pres.bottom_open);
    }
}

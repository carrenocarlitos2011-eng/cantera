//! The *Save picture* dialog: the views of the agents' `render` tool.

use crate::view::camera::{OrbitCamera, FOV_Y};
use cantera_render::{IssueMarker, Options, Side, View};
use cantera_world::{CheckReport, IBox};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewPick {
    Iso,
    Top,
    Side,
    Slice,
    /// What the viewport shows now.
    Camera,
}

pub struct RenderDialog {
    pub open: bool,
    pub view: ViewPick,
    /// Iso corner, 0..=3 clockwise from the north-east.
    pub corner: u8,
    pub side: Side,
    pub slice_y: i32,
    pub size: [u32; 2],
    pub grid: bool,
    /// Circle the issues of the last check.
    pub highlight: bool,
    pub use_selection: bool,
}

impl Default for RenderDialog {
    fn default() -> Self {
        RenderDialog {
            open: false,
            view: ViewPick::Iso,
            corner: 0,
            side: Side::South,
            slice_y: 0,
            size: [1024, 768],
            grid: false,
            highlight: false,
            use_selection: false,
        }
    }
}

/// The viewport's camera as a render view.
pub fn free_view(cam: &OrbitCamera) -> View {
    View::Free {
        eye: cam.eye(),
        target: cam.target,
        fov_deg: FOV_Y.to_degrees(),
    }
}

impl RenderDialog {
    /// Render options and, for a slice, its layer.
    pub fn options(
        &self,
        cam: &OrbitCamera,
        region: Option<IBox>,
        report: Option<&CheckReport>,
    ) -> (Options, Option<i32>) {
        let view = match self.view {
            ViewPick::Iso | ViewPick::Slice => View::Iso {
                corner: self.corner.min(3),
            },
            ViewPick::Top => View::Top,
            ViewPick::Side => View::Side(self.side),
            ViewPick::Camera => free_view(cam),
        };
        let markers = match report.filter(|_| self.highlight) {
            Some(r) => r
                .issues
                .iter()
                .filter_map(IssueMarker::from_issue)
                .collect(),
            None => Vec::new(),
        };
        let opts = Options {
            width: self.size[0].max(1),
            height: self.size[1].max(1),
            view,
            region,
            grid: self.grid,
            markers,
            ..Options::default()
        };
        (opts, (self.view == ViewPick::Slice).then_some(self.slice_y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{UVec3, Vec3};

    #[test]
    fn free_view_uses_camera() {
        let mut cam = OrbitCamera::framing(UVec3::new(10, 6, 8));
        cam.target = Vec3::new(3.0, 2.0, 1.0);
        let d = RenderDialog {
            view: ViewPick::Camera,
            ..RenderDialog::default()
        };
        let (opts, slice) = d.options(&cam, None, None);
        assert_eq!(slice, None);
        let View::Free { eye, target, .. } = opts.view else {
            panic!("the camera view is a free view");
        };
        assert_eq!(target, cam.target);
        assert_eq!(eye, cam.eye());
        assert_eq!((opts.width, opts.height), (1024, 768));
    }
}

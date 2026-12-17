//! Orbit camera around the model: drag to orbit, pan, scroll to zoom.

use glam::{Mat4, UVec3, Vec2, Vec3};

pub const FOV_Y: f32 = std::f32::consts::FRAC_PI_4;
const ORBIT_SPEED: f32 = 0.01;
const PAN_SPEED: f32 = 0.0015;
const MIN_DISTANCE: f32 = 1.0;
const MAX_DISTANCE: f32 = 10_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    /// Radians around +Y.
    pub yaw: f32,
    /// Radians above the horizon.
    pub pitch: f32,
    pub distance: f32,
}

fn max_pitch() -> f32 {
    89f32.to_radians()
}

impl OrbitCamera {
    /// Looks at the center of a `size` grid from far enough to see all of it.
    pub fn framing(size: UVec3) -> Self {
        let extent = size.as_vec3();
        let radius = (extent.length() / 2.0).max(0.5);
        OrbitCamera {
            target: extent / 2.0,
            yaw: 45f32.to_radians(),
            pitch: 30f32.to_radians(),
            distance: (radius / (FOV_Y / 2.0).sin() * 1.05).clamp(MIN_DISTANCE, MAX_DISTANCE),
        }
    }

    pub fn orbit(&mut self, delta: Vec2) {
        self.yaw -= delta.x * ORBIT_SPEED;
        self.pitch = (self.pitch + delta.y * ORBIT_SPEED).clamp(-max_pitch(), max_pitch());
    }

    pub fn pan(&mut self, delta: Vec2) {
        let forward = (self.target - self.eye()).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        self.target += (-right * delta.x + up * delta.y) * self.distance * PAN_SPEED;
    }

    pub fn zoom(&mut self, scroll: f32) {
        self.distance = (self.distance * 0.9f32.powf(scroll)).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(cp * sy, sp, cp * cy) * self.distance
    }

    /// World to clip space (depth 0..1, as wgpu expects).
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let far = self.distance * 4.0 + 1000.0;
        Mat4::perspective_rh(FOV_Y, aspect, 0.1, far)
            * Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }

    /// World-space ray through a point in normalized device coordinates.
    pub fn ray(&self, ndc: Vec2, aspect: f32) -> (Vec3, Vec3) {
        let inv = self.view_proj(aspect).inverse();
        let near = inv.project_point3(ndc.extend(0.0));
        let far = inv.project_point3(ndc.extend(1.0));
        (near, (far - near).normalize())
    }

    pub fn view_proj_with_projection(
        &self,
        aspect: f32,
        projection: ProjectionMode,
        ortho_blend: f32,
    ) -> Mat4 {
        let far = self.distance * 4.0 + 1000.0;
        let view = Mat4::look_at_rh(self.eye(), self.target, Vec3::Y);
        let persp = Mat4::perspective_rh(FOV_Y, aspect, 0.1, far);
        let half_h = (self.distance * (FOV_Y * 0.5).tan()).max(0.5);
        let half_w = half_h * aspect.max(0.01);
        let ortho = Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, -far, far);
        let _ = projection;
        let t = ortho_blend.clamp(0.0, 1.0);
        let proj = if t <= 0.001 {
            persp
        } else if t >= 0.999 {
            ortho
        } else {
            Mat4::from_cols(
                persp.x_axis.lerp(ortho.x_axis, t),
                persp.y_axis.lerp(ortho.y_axis, t),
                persp.z_axis.lerp(ortho.z_axis, t),
                persp.w_axis.lerp(ortho.w_axis, t),
            )
        };
        proj * view
    }

    pub fn ray_with_projection(
        &self,
        ndc: Vec2,
        aspect: f32,
        projection: ProjectionMode,
        ortho_blend: f32,
    ) -> (Vec3, Vec3) {
        let inv = self
            .view_proj_with_projection(aspect, projection, ortho_blend)
            .inverse();
        let near = inv.project_point3(ndc.extend(0.0));
        let far = inv.project_point3(ndc.extend(1.0));
        (near, (far - near).normalize())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NavMode {
    #[default]
    Orbit,
    Fly,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ProjectionMode {
    #[default]
    Perspective,
    Orthographic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoAxis {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
    Iso,
}

pub fn shortest_angle_delta(from: f32, to: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut d = (to - from) % tau;
    if d > std::f32::consts::PI {
        d -= tau;
    } else if d < -std::f32::consts::PI {
        d += tau;
    }
    d
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraRig {
    pub current: OrbitCamera,
    pub goal: OrbitCamera,
    pub ortho_blend: f32,
    pub projection: ProjectionMode,
    pub nav_mode: NavMode,
    pub fly_speed: f32,
    pub turntable: bool,
    pub turntable_rps: f32,
}

impl CameraRig {
    pub fn from_camera(cam: OrbitCamera) -> Self {
        Self {
            current: cam,
            goal: cam,
            ortho_blend: 0.0,
            projection: ProjectionMode::Perspective,
            nav_mode: NavMode::Orbit,
            fly_speed: 18.0,
            turntable: false,
            turntable_rps: 0.08,
        }
    }

    pub fn snap(&mut self, cam: OrbitCamera) {
        self.current = cam;
        self.goal = cam;
    }

    pub fn set_goal(&mut self, cam: OrbitCamera) {
        self.goal = cam;
    }

    pub fn toggle_projection(&mut self) {
        self.projection = match self.projection {
            ProjectionMode::Perspective => ProjectionMode::Orthographic,
            ProjectionMode::Orthographic => ProjectionMode::Perspective,
        };
    }

    pub fn snap_to_axis(&mut self, axis: GizmoAxis) {
        let (yaw, pitch) = match axis {
            GizmoAxis::PosX => (std::f32::consts::FRAC_PI_2, 0.0),
            GizmoAxis::NegX => (-std::f32::consts::FRAC_PI_2, 0.0),
            GizmoAxis::PosY => (0.0, max_pitch()),
            GizmoAxis::NegY => (0.0, -max_pitch()),
            GizmoAxis::PosZ => (0.0, 0.0),
            GizmoAxis::NegZ => (std::f32::consts::PI, 0.0),
            GizmoAxis::Iso => (45f32.to_radians(), 30f32.to_radians()),
        };
        self.goal.yaw = yaw;
        self.goal.pitch = pitch;
    }

    pub fn fly_step(&mut self, forward: f32, right: f32, up: f32, dt: f32, boost: bool) {
        let eye = self.goal.eye();
        let fwd = (self.goal.target - eye).normalize_or(Vec3::NEG_Z);
        let rgt = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
        let mult = if boost { 3.0 } else { 1.0 };
        let delta = (fwd * forward + rgt * right + Vec3::Y * up) * self.fly_speed * mult * dt;
        let new_eye = eye + delta;
        self.goal.target = new_eye + fwd * self.goal.distance;
    }

    /// Exponentially damps `current` toward `goal` (~180 ms settle).
    /// Returns `true` ONLY while motion remains > `1e-4` or turntable is active.
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        if self.turntable {
            self.goal.yaw += self.turntable_rps * std::f32::consts::TAU * dt;
        }
        let alpha = 1.0 - (-dt / 0.055).exp();
        let dyaw = shortest_angle_delta(self.current.yaw, self.goal.yaw);
        let dpitch = self.goal.pitch - self.current.pitch;
        let ddist = self.goal.distance - self.current.distance;
        let dtgt = self.goal.target - self.current.target;
        let target_ortho = match self.projection {
            ProjectionMode::Perspective => 0.0,
            ProjectionMode::Orthographic => 1.0,
        };
        let dortho = target_ortho - self.ortho_blend;

        let active = self.turntable
            || dyaw.abs() > 1e-4
            || dpitch.abs() > 1e-4
            || ddist.abs() > 1e-4
            || dtgt.length() > 1e-4
            || dortho.abs() > 1e-4;

        if active {
            self.current.yaw += dyaw * alpha;
            self.current.pitch += dpitch * alpha;
            self.current.distance += ddist * alpha;
            self.current.target += dtgt * alpha;
            self.ortho_blend += dortho * alpha;
        } else {
            self.current.yaw = self.goal.yaw;
            self.current.pitch = self.goal.pitch;
            self.current.distance = self.goal.distance;
            self.current.target = self.goal.target;
            self.ortho_blend = target_ortho;
        }
        active
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.current
            .view_proj_with_projection(aspect, self.projection, self.ortho_blend)
    }

    pub fn ray(&self, ndc: Vec2, aspect: f32) -> (Vec3, Vec3) {
        self.current
            .ray_with_projection(ndc, aspect, self.projection, self.ortho_blend)
    }
}

/// Conservative frustum test (Gribb–Hartmann planes for wgpu 0..1 depth):
/// returns `false` only when the whole box lies outside at least one plane.
pub fn aabb_visible(view_proj: Mat4, min: Vec3, max: Vec3) -> bool {
    let r0 = view_proj.row(0);
    let r1 = view_proj.row(1);
    let r2 = view_proj.row(2);
    let r3 = view_proj.row(3);
    let planes = [
        r3 + r0, // left
        r3 - r0, // right
        r3 + r1, // bottom
        r3 - r1, // top
        r2,      // near (z >= 0)
        r3 - r2, // far  (z <= w)
    ];
    for p in planes {
        let px = if p.x >= 0.0 { max.x } else { min.x };
        let py = if p.y >= 0.0 { max.y } else { min.y };
        let pz = if p.z >= 0.0 { max.z } else { min.z };
        if p.x * px + p.y * py + p.z * pz + p.w < 0.0 {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_centers_the_model() {
        let size = UVec3::new(10, 20, 30);
        let cam = OrbitCamera::framing(size);
        assert!(cam.target.abs_diff_eq(Vec3::new(5.0, 10.0, 15.0), 1e-5));
        let vp = cam.view_proj(1.0);
        for i in 0..8 {
            let corner = Vec3::new(
                if i & 1 == 0 { 0.0 } else { 10.0 },
                if i & 2 == 0 { 0.0 } else { 20.0 },
                if i & 4 == 0 { 0.0 } else { 30.0 },
            );
            let ndc = vp.project_point3(corner);
            assert!(
                ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0,
                "{corner} -> {ndc}"
            );
            assert!((0.0..=1.0).contains(&ndc.z), "depth {ndc}");
        }
    }

    #[test]
    fn center_ray_hits_target() {
        let mut cam = OrbitCamera::framing(UVec3::new(8, 8, 8));
        cam.orbit(Vec2::new(37.0, -12.0));
        let (origin, dir) = cam.ray(Vec2::ZERO, 1.6);
        assert!((dir.length() - 1.0).abs() < 1e-4);
        let to_target = cam.target - origin;
        let miss = (to_target - dir * to_target.dot(dir)).length();
        assert!(miss < 1e-3, "missed by {miss}");
    }

    #[test]
    fn pitch_is_clamped() {
        let mut cam = OrbitCamera::framing(UVec3::ONE);
        cam.orbit(Vec2::new(0.0, 1e6));
        assert!(cam.pitch.abs() <= 89f32.to_radians() + 1e-6);
        cam.orbit(Vec2::new(0.0, -1e6));
        assert!(cam.pitch.abs() <= 89f32.to_radians() + 1e-6);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut cam = OrbitCamera::framing(UVec3::splat(10));
        cam.zoom(1000.0);
        assert_eq!(cam.distance, 1.0);
        cam.zoom(-1000.0);
        assert_eq!(cam.distance, 10_000.0);
    }

    #[test]
    fn pan_moves_target_sideways() {
        let mut cam = OrbitCamera::framing(UVec3::splat(10));
        let eye_to_target = cam.target - cam.eye();
        let before = cam.target;
        cam.pan(Vec2::new(100.0, 0.0));
        let moved = cam.target - before;
        assert!(moved.length() > 0.0);
        assert!(
            moved.dot(eye_to_target).abs() < 1e-3,
            "pan stays in the view plane"
        );
    }

    fn test_vp() -> Mat4 {
        let cam = OrbitCamera {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 10.0,
        };
        // Eye is at (0, 0, 10), looking toward -Z at (0, 0, 0).
        cam.view_proj(1.0)
    }

    #[test]
    fn box_in_front_visible() {
        let vp = test_vp();
        assert!(aabb_visible(
            vp,
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0)
        ));
    }

    #[test]
    fn box_behind_hidden() {
        let vp = test_vp();
        // Behind the eye (eye is at z = 10, looking toward -Z).
        assert!(!aabb_visible(
            vp,
            Vec3::new(-1.0, -1.0, 15.0),
            Vec3::new(1.0, 1.0, 20.0)
        ));
        // Far to the right outside frustum.
        assert!(!aabb_visible(
            vp,
            Vec3::new(100.0, -1.0, -1.0),
            Vec3::new(110.0, 1.0, 1.0)
        ));
    }

    #[test]
    fn box_crossing_near_plane_visible() {
        let vp = test_vp();
        // Eye is at z = 10, near plane is at z = 9.9.
        assert!(aabb_visible(
            vp,
            Vec3::new(-1.0, -1.0, 9.0),
            Vec3::new(1.0, 1.0, 11.0)
        ));
    }

    #[test]
    fn huge_box_around_camera_visible() {
        let vp = test_vp();
        assert!(aabb_visible(vp, Vec3::splat(-1000.0), Vec3::splat(1000.0)));
    }

    #[test]
    fn exponential_smoothing_converges_frame_rate_independently() {
        let base = OrbitCamera::framing(UVec3::splat(16));
        let mut coarse = CameraRig::from_camera(base);
        let mut fine = CameraRig::from_camera(base);
        coarse.goal.orbit(Vec2::new(40.0, 20.0));
        fine.goal.orbit(Vec2::new(40.0, 20.0));

        for _ in 0..10 {
            coarse.step(0.016);
        }
        for _ in 0..160 {
            fine.step(0.001);
        }
        assert!(
            coarse.current.eye().abs_diff_eq(fine.current.eye(), 1e-2),
            "coarse {:?} vs fine {:?}",
            coarse.current.eye(),
            fine.current.eye()
        );

        for _ in 0..200 {
            coarse.step(0.016);
        }
        assert!(!coarse.step(0.016));
    }

    #[test]
    fn yaw_interpolation_takes_shortest_arc_across_pi() {
        let mut rig = CameraRig::from_camera(OrbitCamera {
            target: Vec3::ZERO,
            yaw: 179f32.to_radians(),
            pitch: 0.0,
            distance: 10.0,
        });
        rig.goal.yaw = -179f32.to_radians();
        rig.step(0.055);
        assert!(
            rig.current.yaw > 179f32.to_radians() || rig.current.yaw < -179f32.to_radians(),
            "yaw moved wrong way: {}",
            rig.current.yaw.to_degrees()
        );
    }

    #[test]
    fn orthographic_ray_hits_world_cells_accurately() {
        let mut rig = CameraRig::from_camera(OrbitCamera {
            target: Vec3::new(5.0, 5.0, 5.0),
            yaw: 0.0,
            pitch: 0.0,
            distance: 20.0,
        });
        rig.projection = ProjectionMode::Orthographic;
        rig.ortho_blend = 1.0;

        let (o1, d1) = rig.ray(Vec2::new(0.0, 0.0), 1.0);
        let (o2, d2) = rig.ray(Vec2::new(0.5, 0.5), 1.0);
        assert!(d1.abs_diff_eq(d2, 1e-4));
        assert!((o2 - o1).length() > 1.0);
    }

    #[test]
    fn fly_mode_wasd_moves_eye_along_view_axes() {
        let mut rig = CameraRig::from_camera(OrbitCamera {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 10.0,
        });
        let before = rig.goal.eye();
        rig.fly_step(1.0, 0.0, 0.0, 0.5, false);
        let after = rig.goal.eye();
        assert!(
            after.z < before.z,
            "moving forward should decrease z: {before} -> {after}"
        );
    }
}

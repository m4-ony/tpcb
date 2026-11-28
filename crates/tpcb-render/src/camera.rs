use glam::{Mat4, Vec2, Vec3, Vec4};

#[derive(Debug, Clone)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y_rad: f32,
    pub near: f32,
    pub far: f32,
    pub orthographic: bool,
    pub ortho_half_h: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 0.003, 0.0),
            distance: 0.088,
            yaw: 0.62,
            pitch: 0.68,
            fov_y_rad: 42.0_f32.to_radians(),
            near: 0.002,
            far: 2.5,
            orthographic: false,
            ortho_half_h: 0.045,
        }
    }
}

impl OrbitCamera {
    pub fn eye_position(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let cy = self.yaw.cos();
        let sy = self.yaw.sin();
        self.target + Vec3::new(self.distance * cp * sy, self.distance * sp, self.distance * cp * cy)
    }

    pub fn view_matrix(&self) -> Mat4 {
        let up = if self.pitch <= -1.40 {
            -Vec3::Z
        } else if self.pitch >= 1.40 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        look_at_rh(self.eye_position(), self.target, up)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        if self.orthographic {
            let half_h = self.ortho_half_h.max(0.005);
            let half_w = half_h * aspect.max(0.1);
            ortho_rh_zo(-half_w, half_w, -half_h, half_h, self.near, self.far)
        } else {
            perspective_rh_zo(self.fov_y_rad, aspect.max(0.1), self.near, self.far)
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    pub fn orbit(&mut self, delta_x: f32, delta_y: f32) {
        self.orbit_clamped(delta_x, delta_y, -1.45, 1.50);
    }

    pub fn orbit_clamped(&mut self, delta_x: f32, delta_y: f32, min_pitch: f32, max_pitch: f32) {
        self.yaw -= delta_x * 0.008;
        self.pitch = (self.pitch + delta_y * 0.008).clamp(min_pitch, max_pitch);
    }

    pub fn pan(&mut self, delta_x: f32, delta_y: f32) {
        let forward = (self.target - self.eye_position()).normalize_or_zero();
        let up_ref = if self.pitch <= -1.40 {
            -Vec3::Z
        } else if self.pitch >= 1.40 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let right = forward.cross(up_ref).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        let scale = if self.orthographic {
            self.ortho_half_h * 0.003
        } else {
            self.distance * 0.0016
        };
        self.target -= right * (delta_x * scale);
        self.target += up * (delta_y * scale);
    }

    pub fn zoom(&mut self, scroll_y: f32) {
        let factor = (1.0 - scroll_y * 0.0018).clamp(0.75, 1.35);
        if self.orthographic {
            self.ortho_half_h = (self.ortho_half_h * factor).clamp(0.008, 0.35);
        } else {
            self.distance = (self.distance * factor).clamp(0.018, 0.65);
        }
    }

    pub fn focus_on(&mut self, pos: Vec3, dist: f32) {
        self.target = pos;
        self.distance = dist.clamp(0.022, 0.45);
    }

    pub fn reset_isometric(&mut self) {
        *self = Self::default();
    }

    pub fn set_top_view(&mut self) {
        self.yaw = 0.0;
        self.pitch = 1.49;
    }

    pub fn set_bottom_view(&mut self) {
        self.yaw = 0.0;
        self.pitch = -1.42;
    }

    pub fn bottom_default() -> Self {
        Self {
            target: Vec3::new(0.0, -0.0016, 0.0),
            distance: 0.088,
            yaw: 0.0,
            pitch: -std::f32::consts::FRAC_PI_2,
            orthographic: true,
            ortho_half_h: 0.048,
            near: 0.001,
            far: 0.5,
            ..Self::default()
        }
    }

    pub fn is_viewing_from_below(&self) -> bool {
        self.eye_position().y < -0.0008
    }

    pub fn set_front_view(&mut self) {
        self.yaw = 0.0;
        self.pitch = 0.18;
    }

    /// Converts viewport normalized UV (`[0..1, 0..1]`, top-left origin) to a 3D world ray `(origin, dir)`.
    pub fn screen_to_ray(&self, uv: [f32; 2], aspect: f32) -> (Vec3, Vec3) {
        let ndc_x = uv[0] * 2.0 - 1.0;
        let ndc_y = 1.0 - uv[1] * 2.0;
        let inv_vp = self.view_proj(aspect).inverse();

        let near_h = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let far_h = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);

        let near_p = near_h.truncate() / near_h.w;
        let far_p = far_h.truncate() / far_h.w;
        let dir = (far_p - near_p).normalize_or_zero();
        (near_p, dir)
    }

    /// Projects a 3D world point onto viewport UV (`[0..1, 0..1]`) + camera distance if in front of camera.
    pub fn project_to_uv(&self, world_pos: Vec3, aspect: f32) -> Option<(Vec2, f32)> {
        let clip = self.view_proj(aspect) * world_pos.extend(1.0);
        if clip.w <= 0.0001 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z < 0.0 || ndc.z > 1.0 {
            return None;
        }
        let u = (ndc.x + 1.0) * 0.5;
        let v = (1.0 - ndc.y) * 0.5;
        if (-0.05..=1.05).contains(&u) && (-0.05..=1.05).contains(&v) {
            let dist = (world_pos - self.eye_position()).length();
            Some((Vec2::new(u, v), dist))
        } else {
            None
        }
    }
}

fn look_at_rh(eye: Vec3, center: Vec3, up: Vec3) -> Mat4 {
    let f = (center - eye).normalize_or_zero();
    let s = f.cross(up).normalize_or_zero();
    let u = s.cross(f);
    Mat4::from_cols(
        Vec4::new(s.x, u.x, -f.x, 0.0),
        Vec4::new(s.y, u.y, -f.y, 0.0),
        Vec4::new(s.z, u.z, -f.z, 0.0),
        Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

/// Right-handed orthographic projection mapping `[near, far]` to `[0.0, 1.0]` WebGPU NDC depth.
fn ortho_rh_zo(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    let rml = right - left;
    let tmb = top - bottom;
    let fmn = far - near;
    Mat4::from_cols(
        Vec4::new(2.0 / rml, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / tmb, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -1.0 / fmn, 0.0),
        Vec4::new(
            -(right + left) / rml,
            -(top + bottom) / tmb,
            -near / fmn,
            1.0,
        ),
    )
}

/// Right-handed perspective projection mapping `[near, far]` to `[0.0, 1.0]` WebGPU NDC depth.
fn perspective_rh_zo(fov_y_rad: f32, aspect: f32, z_near: f32, z_far: f32) -> Mat4 {
    let inv_tan = 1.0 / (0.5 * fov_y_rad).tan();
    let r = 1.0 / (z_near - z_far);
    Mat4::from_cols(
        Vec4::new(inv_tan / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, inv_tan, 0.0, 0.0),
        Vec4::new(0.0, 0.0, z_far * r, -1.0),
        Vec4::new(0.0, 0.0, z_near * z_far * r, 0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bottom_camera_stays_below_perfboard() {
        let mut cam = OrbitCamera::bottom_default();
        assert!(cam.is_viewing_from_below());
        assert!(cam.orthographic);
        cam.zoom(100.0);
        assert!(cam.is_viewing_from_below());
        assert!(cam.ortho_half_h > 0.0);
    }
}

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::picking::Aabb3D;

pub const PERFBOARD_PITCH: f32 = 0.00254; // 2.54 mm standard perfboard pitch
pub const WIRE_HOUSING_H: f32 = 0.0068;
pub const WIRE_HOUSING_Y_OFFSET: f32 = 0.0009;
pub const WIRE_HOUSING_HALF_XZ: f32 = 0.00105;
pub const WIRE_TUBE_RADIUS: f32 = 0.00066;
pub const WIRE_SPLINE_RINGS: usize = 28;
pub const WIRE_COLLISION_CLEARANCE: f32 = 0.0012;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex3D {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    /// `[metallic, roughness, emissive, perfboard_flag]`
    pub pbr: [f32; 4],
    pub uv: [f32; 2],
}

#[derive(Clone)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct CpuMesh {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
}

impl CpuMesh {
    pub fn append_transformed(
        &mut self,
        other: &CpuMesh,
        transform: Mat4,
        emissive_tint: Option<([f32; 3], f32)>,
    ) {
        let base_idx = self.vertices.len() as u32;
        let normal_mat = transform.inverse().transpose();

        for v in &other.vertices {
            let world_p = (transform * Vec3::from_array(v.pos).extend(1.0)).truncate();
            let world_n = (normal_mat * Vec3::from_array(v.normal).extend(0.0))
                .truncate()
                .normalize_or_zero();

            let mut color = v.color;
            let mut pbr = v.pbr;
            if let Some((glow_rgb, glow_amt)) = emissive_tint
                && glow_amt > 0.02
                && v.pbr[0] < 0.5
            {
                let blend = (glow_amt * 0.85).clamp(0.0, 1.0);
                color[0] = color[0] * (1.0 - blend) + glow_rgb[0] * blend;
                color[1] = color[1] * (1.0 - blend) + glow_rgb[1] * blend;
                color[2] = color[2] * (1.0 - blend) + glow_rgb[2] * blend;
                pbr[2] = (pbr[2] + glow_amt * 1.45).min(2.5);
            }

            self.vertices.push(Vertex3D {
                pos: world_p.to_array(),
                normal: world_n.to_array(),
                color,
                pbr,
                uv: v.uv,
            });
        }

        for &idx in &other.indices {
            self.indices.push(base_idx + idx);
        }
    }

    pub fn append_box(
        &mut self,
        center: Vec3,
        half: Vec3,
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
        emissive: f32,
    ) {
        let min = center - half;
        let max = center + half;
        let [x0, y0, z0] = min.to_array();
        let [x1, y1, z1] = max.to_array();

        let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
            ([[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], [0.0, 1.0, 0.0]),
            ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]),
            ([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0]),
            ([[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], [0.0, 0.0, -1.0]),
            ([[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], [1.0, 0.0, 0.0]),
            ([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [-1.0, 0.0, 0.0]),
        ];

        for (verts, normal) in faces {
            let base = self.vertices.len() as u32;
            for pos in verts {
                self.vertices.push(Vertex3D {
                    pos,
                    normal,
                    color,
                    pbr: [metallic, roughness, emissive, 0.0],
                    uv: [0.5, 0.5],
                });
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// Builds the UV-tiled top perfboard surface for custom `cols x rows` dimensions at 2.54mm pitch.
    /// UVs are shifted by `+0.5` when `cols`/`rows` is even so every perfboard hole center lands
    /// on an exact integer multiple of `PERFBOARD_PITCH` `(hx * 2.54mm, hz * 2.54mm)`.
    pub fn build_perfboard_top_surface(cols: u32, rows: u32) -> Self {
        let mut m = Self::default();
        let ci = cols.clamp(20, 100);
        let ri = rows.clamp(16, 80);
        let c = ci as f32;
        let r = ri as f32;
        let hx = c * 0.5 * PERFBOARD_PITCH;
        let hz = r * 0.5 * PERFBOARD_PITCH;
        let y = -0.00002;
        let u_off = if ci.is_multiple_of(2) { 0.5 } else { 0.0 };
        let v_off = if ri.is_multiple_of(2) { 0.5 } else { 0.0 };

        let verts = [
            ([-hx, y,  hz], [u_off,     r + v_off]),
            ([ hx, y,  hz], [c + u_off, r + v_off]),
            ([ hx, y, -hz], [c + u_off, v_off]),
            ([-hx, y, -hz], [u_off,     v_off]),
        ];
        for (pos, uv) in verts {
            m.vertices.push(Vertex3D {
                pos,
                normal: [0.0, 1.0, 0.0],
                color: [1.0, 1.0, 1.0, 1.0],
                pbr: [0.08, 0.68, 0.0, 1.0],
                uv,
            });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        m
    }

    /// Builds the 1.6mm FR4 perfboard slab edges, silkscreen border, 4 silver corner holes, and hovered hole ring.
    pub fn append_perfboard_frame(&mut self, cols: u32, rows: u32, hovered_hole: Option<Vec3>) {
        let hx = (cols.clamp(20, 100) as f32) * 0.5 * PERFBOARD_PITCH;
        let hz = (rows.clamp(16, 80) as f32) * 0.5 * PERFBOARD_PITCH;

        self.append_box(
            Vec3::new(0.0, -0.00084, 0.0),
            Vec3::new(hx + 0.004, 0.00080, hz + 0.004),
            [0.06, 0.065, 0.072, 1.0],
            0.08,
            0.75,
            0.0,
        );

        let frame_col = [0.78, 0.80, 0.84, 1.0];
        let y = 0.00001;
        self.append_box(Vec3::new(0.0, y, -hz - 0.0018), Vec3::new(hx + 0.002, 0.00003, 0.00025), frame_col, 0.0, 0.8, 0.0);
        self.append_box(Vec3::new(0.0, y,  hz + 0.0018), Vec3::new(hx + 0.002, 0.00003, 0.00025), frame_col, 0.0, 0.8, 0.0);
        self.append_box(Vec3::new(-hx - 0.0018, y, 0.0), Vec3::new(0.00025, 0.00003, hz + 0.002), frame_col, 0.0, 0.8, 0.0);
        self.append_box(Vec3::new( hx + 0.0018, y, 0.0), Vec3::new(0.00025, 0.00003, hz + 0.002), frame_col, 0.0, 0.8, 0.0);

        let silver = [0.84, 0.86, 0.90, 1.0];
        for &(cx, cz) in &[
            (-hx - 0.0012, -hz - 0.0012),
            ( hx + 0.0012, -hz - 0.0012),
            (-hx - 0.0012,  hz + 0.0012),
            ( hx + 0.0012,  hz + 0.0012),
        ] {
            self.append_box(Vec3::new(cx, 0.00004, cz), Vec3::new(0.0022, 0.00005, 0.0022), silver, 0.92, 0.20, 0.0);
            self.append_box(Vec3::new(cx, 0.00007, cz), Vec3::new(0.0012, 0.00006, 0.0012), [0.03, 0.03, 0.04, 1.0], 0.0, 0.9, 0.0);
        }

        if let Some(hpos) = hovered_hole {
            self.append_box(
                Vec3::new(hpos.x, 0.00008, hpos.z),
                Vec3::new(0.00118, 0.00006, 0.00118),
                [0.35, 0.72, 1.0, 0.95],
                0.2,
                0.25,
                1.15,
            );
        }
    }

    pub fn append_hitbox_outline(&mut self, aabb: &Aabb3D) {
        let c = (aabb.min + aabb.max) * 0.5;
        let h = (aabb.max - aabb.min) * 0.5;
        let t = 0.00018;
        let col = [0.22, 0.88, 0.55, 0.90];
        for &sy in &[-1.0_f32, 1.0] {
            self.append_box(Vec3::new(c.x, c.y + sy * h.y, c.z - h.z), Vec3::new(h.x, t, t), col, 0.0, 0.5, 0.8);
            self.append_box(Vec3::new(c.x, c.y + sy * h.y, c.z + h.z), Vec3::new(h.x, t, t), col, 0.0, 0.5, 0.8);
            self.append_box(Vec3::new(c.x - h.x, c.y + sy * h.y, c.z), Vec3::new(t, t, h.z), col, 0.0, 0.5, 0.8);
            self.append_box(Vec3::new(c.x + h.x, c.y + sy * h.y, c.z), Vec3::new(t, t, h.z), col, 0.0, 0.5, 0.8);
        }
        for &sx in &[-1.0_f32, 1.0] {
            for &sz in &[-1.0_f32, 1.0] {
                self.append_box(Vec3::new(c.x + sx * h.x, c.y, c.z + sz * h.z), Vec3::new(t, h.y, t), col, 0.0, 0.5, 0.8);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_spline_wire_from_points(
        &mut self,
        start: Vec3,
        end: Vec3,
        centers: &[Vec3],
        base_color: [f32; 3],
        signal_level: f32,
        pulse_phase: f32,
        selected: bool,
    ) {
        let housing_h = WIRE_HOUSING_H;
        let dupont_black = [0.065, 0.068, 0.075, 1.0];
        let pin_metal = [0.88, 0.76, 0.30, 1.0];
        for &anchor in &[start, end] {
            self.append_box(anchor + Vec3::Y * 0.0005, Vec3::new(0.00032, 0.0007, 0.00032), pin_metal, 0.92, 0.20, 0.0);
            self.append_box(
                anchor + Vec3::Y * (WIRE_HOUSING_Y_OFFSET + housing_h * 0.5),
                Vec3::new(WIRE_HOUSING_HALF_XZ, housing_h * 0.5, WIRE_HOUSING_HALF_XZ),
                dupont_black,
                0.06,
                0.55,
                if selected { 0.25 } else { 0.0 },
            );
            self.append_box(
                anchor + Vec3::Y * (WIRE_HOUSING_Y_OFFSET + housing_h * 0.55),
                Vec3::new(0.00108, 0.0008, 0.00045),
                [0.78, 0.80, 0.84, 1.0],
                0.88,
                0.24,
                0.0,
            );
        }

        if centers.len() < 2 {
            return;
        }
        let rings = centers.len() - 1;
        let radial_segs = 12usize;
        let radius = if selected { 0.00082 } else { WIRE_TUBE_RADIUS };

        let mut prev_normal = Vec3::X;
        let ring_base_vertex = self.vertices.len() as u32;

        for i in 0..=rings {
            let t = i as f32 / rings as f32;
            let tangent = if i == 0 {
                (centers[1] - centers[0]).normalize_or_zero()
            } else if i == rings {
                (centers[rings] - centers[rings - 1]).normalize_or_zero()
            } else {
                (centers[i + 1] - centers[i - 1]).normalize_or_zero()
            };

            let mut normal = prev_normal - tangent * prev_normal.dot(tangent);
            if normal.length_squared() < 1e-6 {
                let fallback = if tangent.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                normal = tangent.cross(fallback).normalize_or_zero();
            } else {
                normal = normal.normalize();
            }
            let binormal = tangent.cross(normal).normalize_or_zero();
            prev_normal = normal;

            let mut emissive = if selected { 0.45 } else { 0.03 };
            let mut col = base_color;
            if signal_level > 0.05 {
                let dist = (t - pulse_phase).abs();
                let wrap = dist.min(1.0 - dist);
                let wave = (1.0 - (wrap * 4.2).clamp(0.0, 1.0)).powi(2);
                emissive += signal_level * (0.28 + wave * 1.45);
                col = [
                    (col[0] + wave * 0.45).min(1.0),
                    (col[1] + wave * 0.45).min(1.0),
                    (col[2] + wave * 0.45).min(1.0),
                ];
            }

            for j in 0..radial_segs {
                let angle = (j as f32 / radial_segs as f32) * std::f32::consts::TAU;
                let dir = normal * angle.cos() + binormal * angle.sin();
                let pos = centers[i] + dir * radius;
                self.vertices.push(Vertex3D {
                    pos: pos.to_array(),
                    normal: dir.to_array(),
                    color: [col[0], col[1], col[2], 1.0],
                    pbr: [0.06, 0.34, emissive, 0.0],
                    uv: [0.5, 0.5],
                });
            }
        }

        let stride = radial_segs as u32;
        for i in 0..(rings as u32) {
            let r0 = ring_base_vertex + i * stride;
            let r1 = ring_base_vertex + (i + 1) * stride;
            for j in 0..stride {
                let j_next = (j + 1) % stride;
                let a = r0 + j;
                let b = r0 + j_next;
                let c = r1 + j;
                let d = r1 + j_next;
                // Outward-facing CCW winding around the tube tangent (normal x binormal = +tangent)
                self.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_spline_wire(
        &mut self,
        start: Vec3,
        end: Vec3,
        base_color: [f32; 3],
        signal_level: f32,
        pulse_phase: f32,
        selected: bool,
        obstacles: &[Aabb3D],
    ) {
        let centers = compute_wire_spline(start, end, obstacles);
        self.append_spline_wire_from_points(
            start,
            end,
            &centers,
            base_color,
            signal_level,
            pulse_phase,
            selected,
        );
    }

    pub fn append_solder_bridge(&mut self, from_pad: Vec3, to_pad: Vec3) {
        let mid = (from_pad + to_pad) * 0.5;
        let delta = to_pad - from_pad;
        let half_x = (delta.x.abs() * 0.5).max(0.00065);
        let half_z = (delta.z.abs() * 0.5).max(0.00065);
        self.append_box(
            Vec3::new(mid.x, 0.00018, mid.z),
            Vec3::new(half_x, 0.00016, half_z),
            [0.84, 0.87, 0.92, 1.0],
            0.92,
            0.18,
            0.0,
        );
    }
}

/// Generates a high-resolution 512x512 anti-aliased tileable black FR4 + silver tinned annular
/// solder pad texture representing one 2.54mm perfboard cell.
pub fn generate_perfboard_cell_texture() -> TextureData {
    let size = 512u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let center = (size as f32) * 0.5;

    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5 - center) / center;
            let dy = (y as f32 + 0.5 - center) / center;
            let r = (dx * dx + dy * dy).sqrt();

            let wx = ((x as f32) * 0.14).sin();
            let wy = ((y as f32) * 0.14).sin();
            let weave = (wx * wy * 3.5) as i16;

            let (cr, cg, cb) = if r < 0.33 {
                (6u8, 7u8, 9u8)
            } else if r < 0.39 {
                let t = (r - 0.33) / 0.06;
                let v = (48.0 + t * 130.0) as u8;
                (v, v, (v as u16 + 6).min(255) as u8)
            } else if r < 0.72 {
                let radial = 1.0 - ((r - 0.55).abs() / 0.17).clamp(0.0, 1.0);
                let base = (206.0 + radial * 32.0).min(242.0) as u8;
                (base, base, (base as u16 + 7).min(248) as u8)
            } else if r < 0.76 {
                let t = (r - 0.72) / 0.04;
                let v = (180.0 * (1.0 - t) + 22.0 * t) as u8;
                (v, v, (v as u16 + 4).min(255) as u8)
            } else {
                (
                    (20 + weave).clamp(12, 28) as u8,
                    (21 + weave).clamp(13, 29) as u8,
                    (24 + weave).clamp(15, 32) as u8,
                )
            };

            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = cr;
            rgba[idx + 1] = cg;
            rgba[idx + 2] = cb;
            rgba[idx + 3] = 255;
        }
    }

    TextureData {
        width: size,
        height: size,
        rgba,
    }
}

/// Computes the Dupont housing AABB for a wire plug seated at `anchor`.
pub fn wire_housing_aabb(anchor: Vec3) -> Aabb3D {
    let min = Vec3::new(
        anchor.x - WIRE_HOUSING_HALF_XZ,
        anchor.y + 0.0002,
        anchor.z - WIRE_HOUSING_HALF_XZ,
    );
    let max = Vec3::new(
        anchor.x + WIRE_HOUSING_HALF_XZ,
        anchor.y + WIRE_HOUSING_Y_OFFSET + WIRE_HOUSING_H,
        anchor.z + WIRE_HOUSING_HALF_XZ,
    );
    Aabb3D { min, max }
}

/// Computes the collision-avoiding 3D spline centerline for a Dupont jumper wire.
/// Routes around both component/board hitboxes and previously routed wire hitboxes.
pub fn compute_wire_spline(start: Vec3, end: Vec3, obstacles: &[Aabb3D]) -> Vec<Vec3> {
    let p0 = start + Vec3::Y * (WIRE_HOUSING_H + 0.0006);
    let p3 = end + Vec3::Y * (WIRE_HOUSING_H + 0.0006);
    let span = (p3 - p0).length();
    let base_arch = (span * 0.45).clamp(0.011, 0.036);

    let horiz = Vec3::new(p3.x - p0.x, 0.0, p3.z - p0.z);
    let side = if horiz.length_squared() > 1e-8 {
        Vec3::new(-horiz.z, 0.0, horiz.x).normalize()
    } else {
        Vec3::X
    };

    // Exclude obstacles that contain the wire's own anchor endpoints (e.g. board header or plug itself)
    let active_obs: Vec<Aabb3D> = obstacles
        .iter()
        .copied()
        .filter(|obs| !obs.contains_padded(start, 0.0004) && !obs.contains_padded(end, 0.0004))
        .collect();

    let pad = WIRE_TUBE_RADIUS + WIRE_COLLISION_CLEARANCE * 0.5;

    let sample_and_check = |arch_h: f32, lateral_off: f32| -> (Vec<Vec3>, usize, f32) {
        let p1 = p0 + Vec3::Y * arch_h + side * lateral_off;
        let p2 = p3 + Vec3::Y * arch_h + side * lateral_off;
        let mut pts = Vec::with_capacity(WIRE_SPLINE_RINGS + 1);
        for i in 0..=WIRE_SPLINE_RINGS {
            let t = i as f32 / WIRE_SPLINE_RINGS as f32;
            pts.push(cubic_bezier(p0, p1, p2, p3, t));
        }
        let mut hits = 0usize;
        let mut max_needed_y = 0.0_f32;
        for seg in pts.windows(2).skip(1).take(WIRE_SPLINE_RINGS.saturating_sub(2)) {
            let seg_aabb = Aabb3D::from_segment(seg[0], seg[1], pad);
            for obs in &active_obs {
                if seg_aabb.intersects(obs) {
                    hits += 1;
                    max_needed_y = max_needed_y.max(obs.max.y + pad + 0.0022);
                }
            }
        }
        (pts, hits, max_needed_y)
    };

    // First try lifting arch height cleanly above obstacles
    let mut arch_h = base_arch;
    let mut best_pts = Vec::new();
    let mut best_hits = usize::MAX;

    for _ in 0..10 {
        let (pts, hits, max_needed_y) = sample_and_check(arch_h, 0.0);
        if hits == 0 {
            return pts;
        }
        if hits < best_hits {
            best_hits = hits;
            best_pts = pts;
        }
        let top_anchor = p0.y.max(p3.y);
        let desired_arch = (max_needed_y - top_anchor) * 1.38;
        let next_arch = arch_h.max(desired_arch).max(arch_h + 0.0045);
        if next_arch > 0.085 {
            break;
        }
        arch_h = next_arch;
    }

    // If lifting alone still collides (e.g. stacked wires at similar heights), try lateral offsets + elevation
    for &extra_h in &[0.0_f32, 0.004, 0.009, 0.015] {
        let h_try = (base_arch + extra_h).min(0.085);
        for &lat in &[0.0028_f32, -0.0028, 0.0056, -0.0056, 0.0090, -0.0090] {
            let (pts, hits, _) = sample_and_check(h_try, lat);
            if hits == 0 {
                return pts;
            }
            if hits < best_hits {
                best_hits = hits;
                best_pts = pts;
            }
        }
    }

    best_pts
}

/// Builds the 3D collision hitboxes for a routed jumper wire (both Dupont plug housings + spline tube segments).
pub fn wire_hitboxes(start: Vec3, end: Vec3, centers: &[Vec3]) -> Vec<Aabb3D> {
    let mut out = Vec::with_capacity(centers.len() / 2 + 2);
    out.push(wire_housing_aabb(start));
    out.push(wire_housing_aabb(end));

    // Group every 2 spline segments into a tight AABB capsule around the cable
    let radius = WIRE_TUBE_RADIUS + 0.00025;
    let step = 2usize;
    let mut i = 0usize;
    while i + 1 < centers.len() {
        let j = (i + step).min(centers.len() - 1);
        let mut aabb = Aabb3D::from_segment(centers[i], centers[i + 1], radius);
        for k in (i + 1)..j {
            aabb = aabb.union(&Aabb3D::from_segment(centers[k], centers[k + 1], radius));
        }
        out.push(aabb);
        i = j;
    }
    out
}

fn cubic_bezier(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    p0 * uuu + p1 * (3.0 * uu * t) + p2 * (3.0 * u * tt) + p3 * ttt
}

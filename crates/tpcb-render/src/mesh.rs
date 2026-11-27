use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex3D {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    /// `[metallic, roughness, emissive, _pad]`
    pub pbr: [f32; 4],
}

#[derive(Clone, Default)]
pub struct CpuMesh {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
}

impl CpuMesh {
    pub fn load_glb_bytes(glb_bytes: &[u8]) -> Result<Self, String> {
        let (doc, buffers, _images) =
            gltf::import_slice(glb_bytes).map_err(|e| format!("glTF import error: {e}"))?;

        let mut out = Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            aabb_min: Vec3::splat(f32::INFINITY),
            aabb_max: Vec3::splat(f32::NEG_INFINITY),
        };

        for scene in doc.scenes() {
            for node in scene.nodes() {
                visit_gltf_node(&node, Mat4::IDENTITY, &buffers, &mut out);
            }
        }

        if out.vertices.is_empty() {
            out.aabb_min = Vec3::ZERO;
            out.aabb_max = Vec3::ZERO;
        }

        Ok(out)
    }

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
                // Apply emissive glow primarily to non-metallic body/dome surfaces (not metal leads)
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
                });
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    pub fn append_grid(&mut self) {
        // Subtle dark workbench pad + Blender-style grid lines
        self.append_box(
            Vec3::new(0.0, -0.0006, 0.0),
            Vec3::new(0.11, 0.0005, 0.11),
            [0.10, 0.105, 0.115, 1.0],
            0.0,
            0.95,
            0.0,
        );

        let extent = 0.10_f32;
        let step = 0.010_f32; // 10mm major lines
        for i in -10..=10 {
            let coord = (i as f32) * step;
            let is_axis = i == 0;
            let half_thick = if is_axis { 0.00022 } else { 0.00010 };

            // Line along X (at z = coord)
            let x_col = if is_axis {
                [0.72, 0.24, 0.26, 1.0]
            } else {
                [0.20, 0.21, 0.23, 1.0]
            };
            self.append_box(
                Vec3::new(0.0, 0.00002, coord),
                Vec3::new(extent, 0.00004, half_thick),
                x_col,
                0.0,
                0.9,
                if is_axis { 0.25 } else { 0.0 },
            );

            // Line along Z (at x = coord)
            let z_col = if is_axis {
                [0.24, 0.44, 0.78, 1.0]
            } else {
                [0.20, 0.21, 0.23, 1.0]
            };
            self.append_box(
                Vec3::new(coord, 0.00002, 0.0),
                Vec3::new(half_thick, 0.00004, extent),
                z_col,
                0.0,
                0.9,
                if is_axis { 0.25 } else { 0.0 },
            );
        }
    }

    /// Generates a smooth 3D arched spline wire between `start` and `end`, with optional animated signal pulse.
    pub fn append_spline_wire(
        &mut self,
        start: Vec3,
        end: Vec3,
        base_color: [f32; 3],
        signal_level: f32,
        pulse_phase: f32,
        selected: bool,
    ) {
        let span = (end - start).length();
        let arch_height = (span * 0.42).clamp(0.008, 0.028);
        let p0 = start;
        let p1 = start.lerp(end, 0.28) + Vec3::Y * arch_height;
        let p2 = start.lerp(end, 0.72) + Vec3::Y * arch_height;
        let p3 = end;

        let segments = 18usize;
        let radius = if selected { 0.00072 } else { 0.00052 };

        let mut pts = Vec::with_capacity(segments + 1);
        for i in 0..=segments {
            let t = (i as f32) / (segments as f32);
            pts.push(cubic_bezier(p0, p1, p2, p3, t));
        }

        for i in 0..segments {
            let a = pts[i];
            let b = pts[i + 1];
            let mid_t = (i as f32 + 0.5) / (segments as f32);

            let mut emissive = if selected { 0.55 } else { 0.06 };
            let mut col = base_color;

            if signal_level > 0.05 {
                let dist_to_pulse = (mid_t - pulse_phase).abs();
                let wrap_dist = dist_to_pulse.min(1.0 - dist_to_pulse);
                let wave = (1.0 - (wrap_dist * 4.5).clamp(0.0, 1.0)).powi(2);
                emissive += signal_level * (0.35 + wave * 1.45);
                col = [
                    (col[0] + wave * 0.45).min(1.0),
                    (col[1] + wave * 0.45).min(1.0),
                    (col[2] + wave * 0.45).min(1.0),
                ];
            }

            self.append_oriented_segment(a, b, radius, [col[0], col[1], col[2], 1.0], emissive);
        }
    }

    fn append_oriented_segment(
        &mut self,
        a: Vec3,
        b: Vec3,
        radius: f32,
        color: [f32; 4],
        emissive: f32,
    ) {
        let delta = b - a;
        let len = delta.length();
        if len < 1e-6 {
            return;
        }
        let dir = delta / len;
        let mid = (a + b) * 0.5;
        let rot = Quat::from_rotation_arc(Vec3::Y, dir);
        let transform = Mat4::from_rotation_translation(rot, mid);

        let mut seg = CpuMesh::default();
        seg.append_box(
            Vec3::ZERO,
            Vec3::new(radius, len * 0.52, radius),
            color,
            0.15,
            0.42,
            emissive,
        );
        self.append_transformed(&seg, transform, None);
    }
}

fn cubic_bezier(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    p0 * uuu + p1 * (3.0 * uu * t) + p2 * (3.0 * u * tt) + p3 * ttt
}

fn visit_gltf_node(
    node: &gltf::Node<'_>,
    parent_transform: Mat4,
    buffers: &[gltf::buffer::Data],
    out: &mut CpuMesh,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_transform * local;
    let normal_mat = world.inverse().transpose();

    if let Some(mesh) = node.mesh() {
        for prim in mesh.primitives() {
            let reader = prim.reader(|buffer| Some(&buffers[buffer.index()]));
            let Some(pos_iter) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<[f32; 3]> = pos_iter.collect();
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);

            let pbr = prim.material().pbr_metallic_roughness();
            let color = pbr.base_color_factor();
            let metallic = pbr.metallic_factor();
            let roughness = pbr.roughness_factor();
            let emissive_rgb = prim.material().emissive_factor();
            let emissive = emissive_rgb[0].max(emissive_rgb[1]).max(emissive_rgb[2]);

            let base_vertex = out.vertices.len() as u32;
            for (p, n) in positions.iter().zip(normals.iter()) {
                let wp = (world * Vec3::from_array(*p).extend(1.0)).truncate();
                let wn = (normal_mat * Vec3::from_array(*n).extend(0.0))
                    .truncate()
                    .normalize_or_zero();
                out.aabb_min = out.aabb_min.min(wp);
                out.aabb_max = out.aabb_max.max(wp);

                out.vertices.push(Vertex3D {
                    pos: wp.to_array(),
                    normal: wn.to_array(),
                    color,
                    pbr: [metallic, roughness, emissive, 0.0],
                });
            }

            if let Some(idx_reader) = reader.read_indices() {
                for idx in idx_reader.into_u32() {
                    out.indices.push(base_vertex + idx);
                }
            } else {
                for idx in 0..(positions.len() as u32) {
                    out.indices.push(base_vertex + idx);
                }
            }
        }
    }

    for child in node.children() {
        visit_gltf_node(&child, world, buffers, out);
    }
}

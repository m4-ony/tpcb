use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

pub const PERFBOARD_PITCH: f32 = 0.00254; // 2.54 mm standard perfboard pitch
pub const PERFBOARD_HALF_X: f32 = 0.0889; // 70 holes wide (177.8 mm)
pub const PERFBOARD_HALF_Z: f32 = 0.0635; // 50 holes deep (127.0 mm)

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

#[derive(Clone)]
pub struct CpuSubMesh {
    pub texture_index: Option<usize>,
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Default)]
pub struct CpuModel {
    pub submeshes: Vec<CpuSubMesh>,
    pub textures: Vec<TextureData>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
}

impl CpuModel {
    pub fn load_glb_bytes(glb_bytes: &[u8]) -> Result<Self, String> {
        let (doc, buffers, images) =
            gltf::import_slice(glb_bytes).map_err(|e| format!("glTF import error: {e}"))?;

        let textures: Vec<TextureData> = images
            .iter()
            .map(|img| TextureData {
                width: img.width,
                height: img.height,
                rgba: convert_gltf_image_to_rgba(img),
            })
            .collect();

        let mut buckets: std::collections::BTreeMap<Option<usize>, (Vec<Vertex3D>, Vec<u32>)> =
            std::collections::BTreeMap::new();
        let mut aabb_min = Vec3::splat(f32::INFINITY);
        let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);

        for scene in doc.scenes() {
            for node in scene.nodes() {
                visit_gltf_node_grouped(
                    &node,
                    Mat4::IDENTITY,
                    &buffers,
                    &mut buckets,
                    &mut aabb_min,
                    &mut aabb_max,
                );
            }
        }

        if buckets.is_empty() {
            aabb_min = Vec3::ZERO;
            aabb_max = Vec3::ZERO;
        }

        let submeshes = buckets
            .into_iter()
            .map(|(texture_index, (vertices, indices))| CpuSubMesh {
                texture_index,
                vertices,
                indices,
            })
            .collect();

        Ok(Self {
            submeshes,
            textures,
            aabb_min,
            aabb_max,
        })
    }

    /// Normalizes imported Sketchfab/CAD board GLBs onto the perfboard (`y = 0.0002`).
    /// If the model is already in real-world meters (within 15% of `target_length_m`),
    /// preserves exact CAD X/Z origin so pin anchors align 1:1 without shift.
    pub fn normalize_to_board_footprint(&mut self, target_length_m: f32) {
        let size = self.aabb_max - self.aabb_min;
        let horiz_max = size.x.max(size.z);
        if horiz_max < 1e-6 {
            return;
        }
        let already_metric = (horiz_max - target_length_m).abs() / target_length_m <= 0.15;
        let scale = if already_metric {
            1.0
        } else {
            target_length_m / horiz_max
        };

        let center_x = if already_metric {
            0.0
        } else {
            (self.aabb_min.x + self.aabb_max.x) * 0.5
        };
        let center_z = if already_metric {
            0.0
        } else {
            (self.aabb_min.z + self.aabb_max.z) * 0.5
        };
        let min_y = self.aabb_min.y;

        for sub in &mut self.submeshes {
            for v in &mut sub.vertices {
                v.pos[0] = (v.pos[0] - center_x) * scale;
                v.pos[1] = (v.pos[1] - min_y) * scale + 0.0002;
                v.pos[2] = (v.pos[2] - center_z) * scale;
            }
        }

        self.aabb_min = Vec3::new(
            (self.aabb_min.x - center_x) * scale,
            0.0002,
            (self.aabb_min.z - center_z) * scale,
        );
        self.aabb_max = Vec3::new(
            (self.aabb_max.x - center_x) * scale,
            (self.aabb_max.y - min_y) * scale + 0.0002,
            (self.aabb_max.z - center_z) * scale,
        );
    }

    pub fn total_vertices(&self) -> usize {
        self.submeshes.iter().map(|s| s.vertices.len()).sum()
    }

    pub fn total_indices(&self) -> usize {
        self.submeshes.iter().map(|s| s.indices.len()).sum()
    }
}

#[derive(Clone, Default)]
pub struct CpuMesh {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    pub base_texture: Option<TextureData>,
}

impl CpuMesh {
    pub fn load_glb_bytes(glb_bytes: &[u8]) -> Result<Self, String> {
        let (doc, buffers, images) =
            gltf::import_slice(glb_bytes).map_err(|e| format!("glTF import error: {e}"))?;

        let mut out = Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            aabb_min: Vec3::splat(f32::INFINITY),
            aabb_max: Vec3::splat(f32::NEG_INFINITY),
            base_texture: None,
        };

        // Extract first baseColor texture if the glTF model embeds one (e.g. KiCad/Blender silkscreen)
        if let Some(img) = images.first() {
            let rgba = convert_gltf_image_to_rgba(img);
            out.base_texture = Some(TextureData {
                width: img.width,
                height: img.height,
                rgba,
            });
        }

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

    /// Builds the physical 1.6mm FR4 perfboard slab (top surface UV-tiled at exact 2.54mm pitch).
    pub fn build_perfboard_top_surface() -> Self {
        let mut m = Self::default();
        let hx = PERFBOARD_HALF_X;
        let hz = PERFBOARD_HALF_Z;
        let tiles_x = (hx * 2.0) / PERFBOARD_PITCH;
        let tiles_z = (hz * 2.0) / PERFBOARD_PITCH;
        let y = -0.00002;

        // Top surface with tiled UVs matching exact 2.54mm grid holes
        let verts = [
            ([-hx, y,  hz], [0.0, tiles_z]),
            ([ hx, y,  hz], [tiles_x, tiles_z]),
            ([ hx, y, -hz], [tiles_x, 0.0]),
            ([-hx, y, -hz], [0.0, 0.0]),
        ];
        for (pos, uv) in verts {
            m.vertices.push(Vertex3D {
                pos,
                normal: [0.0, 1.0, 0.0],
                color: [1.0, 1.0, 1.0, 1.0],
                pbr: [0.08, 0.68, 0.0, 1.0], // pbr.w = 1.0 enables metallic silver solder pad shader path
                uv,
            });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        m
    }

    /// Builds the physical 1.6mm FR4 perfboard body edges, silkscreen border frame, and 4 silver mounting holes.
    pub fn append_perfboard_frame(&mut self, hovered_hole: Option<Vec3>) {
        let hx = PERFBOARD_HALF_X;
        let hz = PERFBOARD_HALF_Z;
        // FR4 substrate thickness (1.6mm below top surface)
        self.append_box(
            Vec3::new(0.0, -0.00084, 0.0),
            Vec3::new(hx + 0.004, 0.00080, hz + 0.004),
            [0.06, 0.065, 0.072, 1.0],
            0.08,
            0.75,
            0.0,
        );
        // Subtle white silkscreen perimeter frame
        let frame_col = [0.78, 0.80, 0.84, 1.0];
        let y = 0.00001;
        self.append_box(Vec3::new(0.0, y, -hz - 0.0018), Vec3::new(hx + 0.002, 0.00003, 0.00025), frame_col, 0.0, 0.8, 0.0);
        self.append_box(Vec3::new(0.0, y,  hz + 0.0018), Vec3::new(hx + 0.002, 0.00003, 0.00025), frame_col, 0.0, 0.8, 0.0);
        self.append_box(Vec3::new(-hx - 0.0018, y, 0.0), Vec3::new(0.00025, 0.00003, hz + 0.002), frame_col, 0.0, 0.8, 0.0);
        self.append_box(Vec3::new( hx + 0.0018, y, 0.0), Vec3::new(0.00025, 0.00003, hz + 0.002), frame_col, 0.0, 0.8, 0.0);

        // 4 Silver-plated corner mounting pads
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

        // Interactive hovered 2.54mm perfboard hole highlight ring
        if let Some(hpos) = hovered_hole {
            self.append_box(
                Vec3::new(hpos.x, 0.00008, hpos.z),
                Vec3::new(0.00115, 0.00006, 0.00115),
                [0.35, 0.72, 1.0, 0.95],
                0.2,
                0.25,
                1.1,
            );
        }
    }

    /// Generates an authentic cylindrical Dupont jumper cable with black connector housings,
    /// metallic pin contacts, obstacle-avoiding Bezier routing (checks 3D hitboxes so wires
    /// never clip through boards/LEDs/components), and a continuous 12-sided smooth silicone tube.
    #[allow(clippy::too_many_arguments)]
    pub fn append_spline_wire(
        &mut self,
        start: Vec3,
        end: Vec3,
        base_color: [f32; 3],
        signal_level: f32,
        pulse_phase: f32,
        selected: bool,
        obstacles: &[crate::picking::Aabb3D],
    ) {
        // 1. Dupont connector housings + metallic crimp pins at both ends
        let housing_h = 0.0068_f32;
        let dupont_black = [0.065, 0.068, 0.075, 1.0];
        let pin_metal = [0.88, 0.76, 0.30, 1.0];
        for &anchor in &[start, end] {
            self.append_box(
                anchor + Vec3::Y * 0.0005,
                Vec3::new(0.00032, 0.0007, 0.00032),
                pin_metal,
                0.92,
                0.20,
                0.0,
            );
            self.append_box(
                anchor + Vec3::Y * (0.0009 + housing_h * 0.5),
                Vec3::new(0.00105, housing_h * 0.5, 0.00105),
                dupont_black,
                0.06,
                0.55,
                if selected { 0.25 } else { 0.0 },
            );
            self.append_box(
                anchor + Vec3::Y * (0.0009 + housing_h * 0.55),
                Vec3::new(0.00108, 0.0008, 0.00045),
                [0.78, 0.80, 0.84, 1.0],
                0.88,
                0.24,
                0.0,
            );
        }

        // 2. Obstacle-avoiding cubic Bezier arch: lift arch above any intersected component/board hitbox
        let p0 = start + Vec3::Y * (housing_h + 0.0006);
        let p3 = end + Vec3::Y * (housing_h + 0.0006);
        let span = (p3 - p0).length();
        let mut arch_height = (span * 0.45).clamp(0.011, 0.036);

        for _ in 0..4 {
            let p1_try = p0 + Vec3::Y * arch_height;
            let p2_try = p3 + Vec3::Y * arch_height;
            let mut max_needed_y = 0.0_f32;
            for step in 3..=25 {
                let t = step as f32 / 28.0;
                let pt = cubic_bezier(p0, p1_try, p2_try, p3, t);
                for obs in obstacles {
                    if obs.contains_padded(pt, 0.0016) {
                        max_needed_y = max_needed_y.max(obs.max.y + 0.0055);
                    }
                }
            }
            if max_needed_y > 0.0 {
                let top_anchor = p0.y.max(p3.y);
                arch_height = (arch_height + (max_needed_y - top_anchor).max(0.005)).min(0.065);
            } else {
                break;
            }
        }

        let p1 = p0 + Vec3::Y * arch_height;
        let p2 = p3 + Vec3::Y * arch_height;

        let rings = 28usize;
        let radial_segs = 12usize;
        let radius = if selected { 0.00082 } else { 0.00066 };

        let mut centers = Vec::with_capacity(rings + 1);
        for i in 0..=rings {
            let t = i as f32 / rings as f32;
            centers.push(cubic_bezier(p0, p1, p2, p3, t));
        }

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
                self.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
    }

    /// Draws a tinned silver solder bridge on the perfboard surface linking a component lead pad
    /// to an adjacent perfboard hole where the Dupont jumper plugs in (no clipping through components).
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

            // Fine FR4 fiberglass weave texture
            let wx = ((x as f32) * 0.14).sin();
            let wy = ((y as f32) * 0.14).sin();
            let weave = (wx * wy * 3.5) as i16;

            let (cr, cg, cb) = if r < 0.33 {
                // Deep dark through-hole drill
                (6u8, 7u8, 9u8)
            } else if r < 0.39 {
                // Smooth inner plated copper/tin barrel gradient
                let t = (r - 0.33) / 0.06;
                let v = (48.0 + t * 130.0) as u8;
                (v, v, (v as u16 + 6).min(255) as u8)
            } else if r < 0.72 {
                // Brushed tinned silver annular solder ring pad with subtle radial specular sheen
                let radial = 1.0 - ((r - 0.55).abs() / 0.17).clamp(0.0, 1.0);
                let base = (206.0 + radial * 32.0).min(242.0) as u8;
                (base, base, (base as u16 + 7).min(248) as u8)
            } else if r < 0.76 {
                // Anti-aliased solder-mask bevel transition
                let t = (r - 0.72) / 0.04;
                let v = (180.0 * (1.0 - t) + 22.0 * t) as u8;
                (v, v, (v as u16 + 4).min(255) as u8)
            } else {
                // Matte black FR4 solder mask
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

fn convert_gltf_image_to_rgba(img: &gltf::image::Data) -> Vec<u8> {
    match img.format {
        gltf::image::Format::R8G8B8A8 => img.pixels.clone(),
        gltf::image::Format::R8G8B8 => {
            let mut out = Vec::with_capacity((img.width * img.height * 4) as usize);
            for &[r, g, b] in img.pixels.as_chunks::<3>().0 {
                out.extend_from_slice(&[r, g, b, 255]);
            }
            out
        }
        _ => vec![255u8; (img.width * img.height * 4) as usize],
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
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.5, 0.5]; positions.len()]);

            let pbr = prim.material().pbr_metallic_roughness();
            let color = pbr.base_color_factor();
            let metallic = pbr.metallic_factor();
            let roughness = pbr.roughness_factor();
            let emissive_rgb = prim.material().emissive_factor();
            let emissive = emissive_rgb[0].max(emissive_rgb[1]).max(emissive_rgb[2]);

            let base_vertex = out.vertices.len() as u32;
            for ((p, n), uv) in positions.iter().zip(normals.iter()).zip(uvs.iter()) {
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
                    uv: *uv,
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

fn visit_gltf_node_grouped(
    node: &gltf::Node<'_>,
    parent_transform: Mat4,
    buffers: &[gltf::buffer::Data],
    buckets: &mut std::collections::BTreeMap<Option<usize>, (Vec<Vertex3D>, Vec<u32>)>,
    aabb_min: &mut Vec3,
    aabb_max: &mut Vec3,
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
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_else(|| vec![[0.5, 0.5]; positions.len()]);

            let pbr = prim.material().pbr_metallic_roughness();
            let tex_idx = pbr
                .base_color_texture()
                .map(|info| info.texture().source().index());
            let color = pbr.base_color_factor();
            let metallic = pbr.metallic_factor();
            let roughness = pbr.roughness_factor();
            let emissive_rgb = prim.material().emissive_factor();
            let emissive = emissive_rgb[0].max(emissive_rgb[1]).max(emissive_rgb[2]);

            let (verts, idxs) = buckets.entry(tex_idx).or_default();
            let base_vertex = verts.len() as u32;

            for ((p, n), uv) in positions.iter().zip(normals.iter()).zip(uvs.iter()) {
                let wp = (world * Vec3::from_array(*p).extend(1.0)).truncate();
                let wn = (normal_mat * Vec3::from_array(*n).extend(0.0))
                    .truncate()
                    .normalize_or_zero();
                *aabb_min = aabb_min.min(wp);
                *aabb_max = aabb_max.max(wp);

                verts.push(Vertex3D {
                    pos: wp.to_array(),
                    normal: wn.to_array(),
                    color,
                    pbr: [metallic, roughness, emissive, 0.0],
                    uv: *uv,
                });
            }

            if let Some(idx_reader) = reader.read_indices() {
                for idx in idx_reader.into_u32() {
                    idxs.push(base_vertex + idx);
                }
            } else {
                for idx in 0..(positions.len() as u32) {
                    idxs.push(base_vertex + idx);
                }
            }
        }
    }

    for child in node.children() {
        visit_gltf_node_grouped(&child, world, buffers, buckets, aabb_min, aabb_max);
    }
}

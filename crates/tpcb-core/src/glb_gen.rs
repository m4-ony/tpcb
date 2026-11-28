use std::f32::consts::TAU;
use serde_json::json;

struct RawPart {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u16>,
    min: [f32; 3],
    max: [f32; 3],
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
}

/// Builds a spec-compliant binary glTF 2.0 (`.glb`) file with smooth curved and SMD primitives.
pub struct GlbBuilder {
    parts: Vec<RawPart>,
}

impl Default for GlbBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl GlbBuilder {
    pub fn new() -> Self {
        Self { parts: Vec::new() }
    }

    pub fn add_box(
        &mut self,
        center: [f32; 3],
        half: [f32; 3],
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
    ) -> &mut Self {
        let min = [center[0] - half[0], center[1] - half[1], center[2] - half[2]];
        let max = [center[0] + half[0], center[1] + half[1], center[2] + half[2]];
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;

        let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
            ([[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], [0.0, 1.0, 0.0]),
            ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]),
            ([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0]),
            ([[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], [0.0, 0.0, -1.0]),
            ([[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], [1.0, 0.0, 0.0]),
            ([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [-1.0, 0.0, 0.0]),
        ];

        let mut positions = Vec::with_capacity(24);
        let mut normals = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);

        for (fi, (verts, norm)) in faces.iter().enumerate() {
            let base = (fi * 4) as u16;
            for v in verts {
                positions.push(*v);
                normals.push(*norm);
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        self.parts.push(RawPart {
            positions,
            normals,
            indices,
            min,
            max,
            color,
            metallic,
            roughness,
        });
        self
    }

    /// Smooth vertical cylinder centered at `center` along the Y axis.
    #[allow(clippy::too_many_arguments)]
    pub fn add_cylinder_y(
        &mut self,
        center: [f32; 3],
        radius: f32,
        height: f32,
        segments: usize,
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
    ) -> &mut Self {
        let segs = segments.max(6);
        let half_h = height * 0.5;
        let y0 = center[1] - half_h;
        let y1 = center[1] + half_h;

        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();

        // Side wall
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let base = positions.len() as u16;

            positions.push([center[0] + radius * c0, y0, center[2] + radius * s0]);
            normals.push([c0, 0.0, s0]);
            positions.push([center[0] + radius * c1, y0, center[2] + radius * s1]);
            normals.push([c1, 0.0, s1]);
            positions.push([center[0] + radius * c1, y1, center[2] + radius * s1]);
            normals.push([c1, 0.0, s1]);
            positions.push([center[0] + radius * c0, y1, center[2] + radius * s0]);
            normals.push([c0, 0.0, s0]);

            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        // Top cap (+Y)
        let top_center = positions.len() as u16;
        positions.push([center[0], y1, center[2]]);
        normals.push([0.0, 1.0, 0.0]);
        for i in 0..segs {
            let a = (i as f32 / segs as f32) * TAU;
            positions.push([center[0] + radius * a.cos(), y1, center[2] + radius * a.sin()]);
            normals.push([0.0, 1.0, 0.0]);
        }
        for i in 0..segs {
            let curr = top_center + 1 + i as u16;
            let next = top_center + 1 + ((i + 1) % segs) as u16;
            indices.extend_from_slice(&[top_center, next, curr]);
        }

        // Bottom cap (-Y)
        let bot_center = positions.len() as u16;
        positions.push([center[0], y0, center[2]]);
        normals.push([0.0, -1.0, 0.0]);
        for i in 0..segs {
            let a = (i as f32 / segs as f32) * TAU;
            positions.push([center[0] + radius * a.cos(), y0, center[2] + radius * a.sin()]);
            normals.push([0.0, -1.0, 0.0]);
        }
        for i in 0..segs {
            let curr = bot_center + 1 + i as u16;
            let next = bot_center + 1 + ((i + 1) % segs) as u16;
            indices.extend_from_slice(&[bot_center, curr, next]);
        }

        let (min, max) = compute_bounds(&positions);
        self.parts.push(RawPart {
            positions,
            normals,
            indices,
            min,
            max,
            color,
            metallic,
            roughness,
        });
        self
    }

    /// Smooth horizontal cylinder along the X axis (for axial resistors, barrel jacks).
    #[allow(clippy::too_many_arguments)]
    pub fn add_cylinder_x(
        &mut self,
        center: [f32; 3],
        radius: f32,
        length: f32,
        segments: usize,
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
    ) -> &mut Self {
        let segs = segments.max(6);
        let half_l = length * 0.5;
        let x0 = center[0] - half_l;
        let x1 = center[0] + half_l;

        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();

        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let base = positions.len() as u16;

            positions.push([x0, center[1] + radius * c0, center[2] + radius * s0]);
            normals.push([0.0, c0, s0]);
            positions.push([x1, center[1] + radius * c0, center[2] + radius * s0]);
            normals.push([0.0, c0, s0]);
            positions.push([x1, center[1] + radius * c1, center[2] + radius * s1]);
            normals.push([0.0, c1, s1]);
            positions.push([x0, center[1] + radius * c1, center[2] + radius * s1]);
            normals.push([0.0, c1, s1]);

            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        // End caps
        for &(x, nx) in &[(x0, -1.0_f32), (x1, 1.0_f32)] {
            let cap_c = positions.len() as u16;
            positions.push([x, center[1], center[2]]);
            normals.push([nx, 0.0, 0.0]);
            for i in 0..segs {
                let a = (i as f32 / segs as f32) * TAU;
                positions.push([x, center[1] + radius * a.cos(), center[2] + radius * a.sin()]);
                normals.push([nx, 0.0, 0.0]);
            }
            for i in 0..segs {
                let curr = cap_c + 1 + i as u16;
                let next = cap_c + 1 + ((i + 1) % segs) as u16;
                if nx > 0.0 {
                    indices.extend_from_slice(&[cap_c, curr, next]);
                } else {
                    indices.extend_from_slice(&[cap_c, next, curr]);
                }
            }
        }

        let (min, max) = compute_bounds(&positions);
        self.parts.push(RawPart {
            positions,
            normals,
            indices,
            min,
            max,
            color,
            metallic,
            roughness,
        });
        self
    }

    /// Smooth upper hemisphere (+Y) centered at `base_center` (for 5mm LED domes).
    #[allow(clippy::too_many_arguments)]
    pub fn add_hemisphere_y(
        &mut self,
        base_center: [f32; 3],
        radius: f32,
        stacks: usize,
        slices: usize,
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
    ) -> &mut Self {
        let stacks = stacks.max(4);
        let slices = slices.max(8);
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();

        for st in 0..=stacks {
            let phi = (st as f32 / stacks as f32) * (TAU * 0.25);
            let y = phi.sin();
            let r_ring = phi.cos();
            for sl in 0..=slices {
                let theta = (sl as f32 / slices as f32) * TAU;
                let x = r_ring * theta.cos();
                let z = r_ring * theta.sin();
                positions.push([
                    base_center[0] + radius * x,
                    base_center[1] + radius * y,
                    base_center[2] + radius * z,
                ]);
                normals.push([x, y, z]);
            }
        }

        let stride = (slices + 1) as u16;
        for st in 0..stacks {
            for sl in 0..slices {
                let a = (st as u16) * stride + sl as u16;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }

        let (min, max) = compute_bounds(&positions);
        self.parts.push(RawPart {
            positions,
            normals,
            indices,
            min,
            max,
            color,
            metallic,
            roughness,
        });
        self
    }

    /// Adds a realistic 0603 SMD passive component (resistor or MLCC capacitor) with solder pads.
    pub fn add_smd_0603(&mut self, center: [f32; 3], rotate_90: bool, is_cap: bool) -> &mut Self {
        let body_col = if is_cap {
            [0.64, 0.48, 0.30, 1.0] // MLCC tan ceramic
        } else {
            [0.08, 0.08, 0.09, 1.0] // Thick-film black resistor
        };
        let solder = [0.80, 0.82, 0.86, 1.0];
        if !rotate_90 {
            self.add_box(center, [0.00055, 0.00028, 0.00040], body_col, 0.1, 0.45);
            self.add_box([center[0] - 0.00065, center[1], center[2]], [0.00022, 0.00030, 0.00042], solder, 0.9, 0.22);
            self.add_box([center[0] + 0.00065, center[1], center[2]], [0.00022, 0.00030, 0.00042], solder, 0.9, 0.22);
        } else {
            self.add_box(center, [0.00040, 0.00028, 0.00055], body_col, 0.1, 0.45);
            self.add_box([center[0], center[1], center[2] - 0.00065], [0.00042, 0.00030, 0.00022], solder, 0.9, 0.22);
            self.add_box([center[0], center[1], center[2] + 0.00065], [0.00042, 0.00030, 0.00022], solder, 0.9, 0.22);
        }
        self
    }

    /// Adds a realistic SMD tactile micro-switch with metallic shell and cylindrical actuator.
    pub fn add_smd_tactile_switch(&mut self, center: [f32; 3], cap_color: [f32; 4]) -> &mut Self {
        // White/ivory base
        self.add_box(center, [0.0020, 0.00055, 0.0014], [0.88, 0.87, 0.82, 1.0], 0.05, 0.55);
        // Brushed steel retaining cover
        self.add_box([center[0], center[1] + 0.00048, center[2]], [0.0018, 0.00018, 0.00125], [0.78, 0.80, 0.84, 1.0], 0.88, 0.24);
        // Cylindrical actuator button
        self.add_cylinder_y([center[0], center[1] + 0.0009, center[2]], 0.00072, 0.00075, 14, cap_color, 0.05, 0.4);
        // 4 gull-wing solder legs
        let solder = [0.82, 0.84, 0.88, 1.0];
        for sx in [-0.0022, 0.0022] {
            for sz in [-0.0009, 0.0009] {
                self.add_box([center[0] + sx, center[1] - 0.00028, center[2] + sz], [0.00032, 0.00018, 0.00022], solder, 0.9, 0.22);
            }
        }
        self
    }

    /// Adds a plated copper/gold mounting hole ring with dark drill center.
    pub fn add_mounting_hole(&mut self, x: f32, y_top: f32, z: f32, outer_r: f32, inner_r: f32) -> &mut Self {
        self.add_cylinder_y([x, y_top + 0.00004, z], outer_r, 0.00008, 16, [0.88, 0.74, 0.28, 1.0], 0.9, 0.22);
        self.add_cylinder_y([x, y_top + 0.00006, z], inner_r, 0.00010, 16, [0.04, 0.04, 0.05, 1.0], 0.0, 0.9);
        self
    }

    pub fn finish(&self) -> Vec<u8> {
        let mut bin = Vec::<u8>::new();
        let mut buffer_views = Vec::new();
        let mut accessors = Vec::new();
        let mut materials = Vec::new();
        let mut primitives = Vec::new();

        for (mat_idx, part) in self.parts.iter().enumerate() {
            // Positions
            pad4(&mut bin, 0);
            let pos_offset = bin.len();
            for p in &part.positions {
                for c in p {
                    bin.extend_from_slice(&c.to_le_bytes());
                }
            }
            let pos_len = bin.len() - pos_offset;
            let pos_bv = buffer_views.len();
            buffer_views.push(json!({
                "buffer": 0,
                "byteOffset": pos_offset,
                "byteLength": pos_len,
                "target": 34962
            }));
            let pos_acc = accessors.len();
            accessors.push(json!({
                "bufferView": pos_bv,
                "componentType": 5126,
                "count": part.positions.len(),
                "type": "VEC3",
                "min": part.min,
                "max": part.max
            }));

            // Normals
            pad4(&mut bin, 0);
            let norm_offset = bin.len();
            for n in &part.normals {
                for c in n {
                    bin.extend_from_slice(&c.to_le_bytes());
                }
            }
            let norm_len = bin.len() - norm_offset;
            let norm_bv = buffer_views.len();
            buffer_views.push(json!({
                "buffer": 0,
                "byteOffset": norm_offset,
                "byteLength": norm_len,
                "target": 34962
            }));
            let norm_acc = accessors.len();
            accessors.push(json!({
                "bufferView": norm_bv,
                "componentType": 5126,
                "count": part.normals.len(),
                "type": "VEC3"
            }));

            // Indices
            pad4(&mut bin, 0);
            let idx_offset = bin.len();
            for idx in &part.indices {
                bin.extend_from_slice(&idx.to_le_bytes());
            }
            let idx_len = bin.len() - idx_offset;
            let idx_bv = buffer_views.len();
            buffer_views.push(json!({
                "buffer": 0,
                "byteOffset": idx_offset,
                "byteLength": idx_len,
                "target": 34963
            }));
            let idx_acc = accessors.len();
            accessors.push(json!({
                "bufferView": idx_bv,
                "componentType": 5123,
                "count": part.indices.len(),
                "type": "SCALAR"
            }));

            materials.push(json!({
                "pbrMetallicRoughness": {
                    "baseColorFactor": part.color,
                    "metallicFactor": part.metallic,
                    "roughnessFactor": part.roughness
                }
            }));

            primitives.push(json!({
                "attributes": {
                    "POSITION": pos_acc,
                    "NORMAL": norm_acc
                },
                "indices": idx_acc,
                "material": mat_idx
            }));
        }

        pad4(&mut bin, 0);

        let gltf_json = json!({
            "asset": {
                "version": "2.0",
                "generator": "T-PCB 1:1 Replica GLB Builder"
            },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "mesh": 0, "name": "RootMesh" }],
            "meshes": [{ "primitives": primitives }],
            "materials": materials,
            "accessors": accessors,
            "bufferViews": buffer_views,
            "buffers": [{ "byteLength": bin.len() }]
        });

        let mut json_bytes = serde_json::to_vec(&gltf_json).unwrap_or_default();
        pad4(&mut json_bytes, b' ');

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());

        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);

        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);
        glb
    }
}

fn compute_bounds(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in positions {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    (min, max)
}

fn pad4(buf: &mut Vec<u8>, pad_byte: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(pad_byte);
    }
}

/// 1:1 dimensional replica of the DOIT ESP32 DevKit V1 (30-pin, 28mm x 52mm x 1.6mm).
pub fn build_esp32_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let pcb_top = 0.0016;

    // 1. Matte black FR4 PCB substrate (1.6mm thick) + subtle copper core edge
    b.add_box([0.0, 0.0008, 0.0], [0.0140, 0.0008, 0.0258], [0.075, 0.082, 0.092, 1.0], 0.08, 0.72);
    // White silkscreen border frame lines on PCB top
    b.add_box([0.0, pcb_top + 0.00003, -0.0248], [0.0132, 0.00003, 0.00018], [0.85, 0.86, 0.88, 1.0], 0.0, 0.8);
    b.add_box([0.0, pcb_top + 0.00003,  0.0248], [0.0132, 0.00003, 0.00018], [0.85, 0.86, 0.88, 1.0], 0.0, 0.8);

    // 4 Corner mounting holes with gold annular rings
    for &(mx, mz) in &[
        (-0.0114, -0.0230),
        ( 0.0114, -0.0230),
        (-0.0114,  0.0230),
        ( 0.0114,  0.0230),
    ] {
        b.add_mounting_hole(mx, pcb_top, mz, 0.00165, 0.00105);
    }

    // 2. ESP-WROOM-32 Module (18mm x 25.5mm)
    // Module carrier PCB
    b.add_box([0.0, pcb_top + 0.0004, -0.0130], [0.0090, 0.0004, 0.0127], [0.055, 0.060, 0.068, 1.0], 0.1, 0.65);
    // Brushed aluminum RF shield can (15.8mm x 18mm x 2.6mm) with stepped bevel top
    b.add_box([0.0, pcb_top + 0.0019, -0.0096], [0.0080, 0.00125, 0.0088], [0.78, 0.80, 0.83, 1.0], 0.88, 0.24);
    b.add_box([0.0, pcb_top + 0.0032, -0.0096], [0.0076, 0.00012, 0.0084], [0.83, 0.85, 0.88, 1.0], 0.90, 0.20);
    // Laser-etched dark mark band on RF shield
    b.add_box([0.0, pcb_top + 0.00334, -0.0105], [0.0052, 0.00002, 0.0012], [0.48, 0.50, 0.54, 1.0], 0.6, 0.45);
    b.add_box([0.0, pcb_top + 0.00334, -0.0075], [0.0040, 0.00002, 0.0006], [0.48, 0.50, 0.54, 1.0], 0.6, 0.45);

    // Castellated solder pads around ESP-WROOM-32 (left, right, bottom edges)
    let solder = [0.84, 0.86, 0.89, 1.0];
    for i in 0..14 {
        let z = -0.0175 + (i as f32) * 0.00127;
        b.add_box([-0.0091, pcb_top + 0.00032, z], [0.00045, 0.00032, 0.00032], solder, 0.92, 0.20);
        b.add_box([ 0.0091, pcb_top + 0.00032, z], [0.00045, 0.00032, 0.00032], solder, 0.92, 0.20);
    }
    for i in 0..10 {
        let x = -0.0057 + (i as f32) * 0.00127;
        b.add_box([x, pcb_top + 0.00032, -0.0003], [0.00032, 0.00032, 0.00045], solder, 0.92, 0.20);
    }

    // Meandered PCB Wi-Fi antenna trace (copper/gold) on top clearance zone
    let gold = [0.88, 0.72, 0.24, 1.0];
    b.add_box([-0.0062, pcb_top + 0.00084, -0.0218], [0.00035, 0.00005, 0.0026], gold, 0.92, 0.18);
    b.add_box([-0.0034, pcb_top + 0.00084, -0.0242], [0.0031, 0.00005, 0.00035], gold, 0.92, 0.18);
    b.add_box([-0.0006, pcb_top + 0.00084, -0.0222], [0.00035, 0.00005, 0.0021], gold, 0.92, 0.18);
    b.add_box([ 0.0024, pcb_top + 0.00084, -0.0204], [0.0031, 0.00005, 0.00035], gold, 0.92, 0.18);
    b.add_box([ 0.0054, pcb_top + 0.00084, -0.0224], [0.00035, 0.00005, 0.0021], gold, 0.92, 0.18);
    b.add_box([ 0.0068, pcb_top + 0.00084, -0.0242], [0.0017, 0.00005, 0.00035], gold, 0.92, 0.18);

    // 3. CP2102 QFN-28 USB-to-UART Bridge IC (5mm x 5mm) with perimeter pads & Pin-1 dot
    let cp_z = 0.0075;
    b.add_box([0.0, pcb_top + 0.00045, cp_z], [0.0025, 0.00045, 0.0025], [0.07, 0.07, 0.08, 1.0], 0.12, 0.42);
    b.add_cylinder_y([-0.0017, pcb_top + 0.00092, cp_z - 0.0017], 0.00028, 0.00004, 10, [0.75, 0.75, 0.78, 1.0], 0.0, 0.6);
    for i in 0..7 {
        let off = -0.0018 + (i as f32) * 0.0006;
        b.add_box([-0.0027, pcb_top + 0.00018, cp_z + off], [0.00025, 0.00018, 0.00016], solder, 0.9, 0.22);
        b.add_box([ 0.0027, pcb_top + 0.00018, cp_z + off], [0.00025, 0.00018, 0.00016], solder, 0.9, 0.22);
        b.add_box([off, pcb_top + 0.00018, cp_z - 0.0027], [0.00016, 0.00018, 0.00025], solder, 0.9, 0.22);
        b.add_box([off, pcb_top + 0.00018, cp_z + 0.0027], [0.00016, 0.00018, 0.00025], solder, 0.9, 0.22);
    }

    // 4. AMS1117-3.3 SOT-223 Voltage Regulator with large thermal tab & 3 gull-wing leads
    let ldo_x = -0.0056;
    let ldo_z = 0.0142;
    b.add_box([ldo_x, pcb_top + 0.00075, ldo_z], [0.0018, 0.00075, 0.0032], [0.08, 0.08, 0.09, 1.0], 0.12, 0.45);
    b.add_box([ldo_x - 0.0021, pcb_top + 0.00032, ldo_z], [0.00055, 0.00032, 0.0016], solder, 0.92, 0.20);
    for dz in [-0.0022, 0.0, 0.0022] {
        b.add_box([ldo_x + 0.0022, pcb_top + 0.00025, ldo_z + dz], [0.00055, 0.00025, 0.00036], solder, 0.92, 0.20);
    }

    // 5. Auto-reset dual SOT-23 NPN transistors + SMD 0603 resistor/capacitor array
    for &(tx, tz) in &[(0.0055, 0.0130), (0.0055, 0.0160)] {
        b.add_box([tx, pcb_top + 0.00045, tz], [0.0007, 0.00045, 0.0014], [0.08, 0.08, 0.09, 1.0], 0.1, 0.45);
        b.add_box([tx - 0.0009, pcb_top + 0.00018, tz], [0.00028, 0.00018, 0.00022], solder, 0.9, 0.22);
        b.add_box([tx + 0.0009, pcb_top + 0.00018, tz - 0.0008], [0.00028, 0.00018, 0.00022], solder, 0.9, 0.22);
        b.add_box([tx + 0.0009, pcb_top + 0.00018, tz + 0.0008], [0.00028, 0.00018, 0.00022], solder, 0.9, 0.22);
    }
    b.add_smd_0603([-0.0068, pcb_top + 0.00028, 0.0055], false, true);
    b.add_smd_0603([-0.0068, pcb_top + 0.00028, 0.0082], false, true);
    b.add_smd_0603([ 0.0068, pcb_top + 0.00028, 0.0055], false, false);
    b.add_smd_0603([ 0.0068, pcb_top + 0.00028, 0.0082], false, false);
    b.add_smd_0603([ 0.0000, pcb_top + 0.00028, 0.0145], true, true);
    b.add_smd_0603([ 0.0022, pcb_top + 0.00028, 0.0145], true, false);

    // Onboard Power LED (red 0603) and GPIO2 LED (blue 0603) housings
    b.add_box([-0.0055, pcb_top + 0.00032, 0.0190], [0.00075, 0.00032, 0.00045], [0.75, 0.16, 0.14, 1.0], 0.1, 0.25);
    b.add_box([ 0.0055, pcb_top + 0.00032, 0.0190], [0.00075, 0.00032, 0.00045], [0.16, 0.42, 0.85, 1.0], 0.1, 0.25);

    // 6. Micro-USB Receptacle (metallic shell + dark recessed cavity + contact tongue)
    let usb_z = 0.0238;
    b.add_box([0.0, pcb_top + 0.0014, usb_z], [0.0039, 0.0014, 0.0028], [0.80, 0.82, 0.85, 1.0], 0.92, 0.20);
    // Dark port opening on +Z front face
    b.add_box([0.0, pcb_top + 0.0013, usb_z + 0.00265], [0.0033, 0.00095, 0.00025], [0.03, 0.03, 0.04, 1.0], 0.0, 0.9);
    // Inner contact tongue
    b.add_box([0.0, pcb_top + 0.0014, usb_z + 0.0022], [0.0024, 0.00022, 0.0008], [0.18, 0.18, 0.20, 1.0], 0.2, 0.5);

    // 7. EN & BOOT SMD Tactile Switches
    b.add_smd_tactile_switch([-0.0072, pcb_top + 0.00055, 0.0212], [0.14, 0.14, 0.16, 1.0]);
    b.add_smd_tactile_switch([ 0.0072, pcb_top + 0.00055, 0.0212], [0.14, 0.14, 0.16, 1.0]);

    // 8. Dual 15-pin 2.54mm male pin headers (individual insulator blocks, gold annular pads & square posts)
    for &hx in &[-0.0127_f32, 0.0127_f32] {
        for i in -7..=7 {
            let z = (i as f32) * 0.00254;
            // Gold PCB pad ring
            b.add_cylinder_y([hx, pcb_top + 0.00004, z], 0.00095, 0.00008, 12, gold, 0.9, 0.22);
            // Individual black plastic header collar (2.4mm x 2.4mm x 2.5mm)
            b.add_box([hx, pcb_top + 0.00125, z], [0.00118, 0.00125, 0.00118], [0.06, 0.06, 0.07, 1.0], 0.05, 0.78);
            // Gold-plated 0.64mm square pin post extending above & slightly below
            b.add_box([hx, pcb_top + 0.0028, z], [0.00032, 0.0021, 0.00032], gold, 0.94, 0.18);
        }
    }

    b.finish()
}

/// 1:1 dimensional replica of the Arduino Uno R3 (53.3mm x 68.6mm x 1.6mm).
pub fn build_arduino_uno_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let pcb_top = 0.0016;
    let solder = [0.84, 0.86, 0.89, 1.0];
    let gold = [0.88, 0.72, 0.24, 1.0];

    // 1. Authentic Arduino Teal FR4 PCB (53.3mm x 68.6mm)
    b.add_box([0.0, 0.0008, 0.0], [0.0266, 0.0008, 0.0343], [0.015, 0.39, 0.44, 1.0], 0.08, 0.58);
    // White silkscreen outline
    b.add_box([0.0, pcb_top + 0.00003, -0.0332], [0.0255, 0.00003, 0.00022], [0.92, 0.94, 0.95, 1.0], 0.0, 0.8);
    b.add_box([0.0, pcb_top + 0.00003,  0.0332], [0.0255, 0.00003, 0.00022], [0.92, 0.94, 0.95, 1.0], 0.0, 0.8);

    // 4 Mounting holes (authentic Uno asymmetric pattern)
    for &(mx, mz) in &[
        (-0.0235, -0.0195),
        ( 0.0235, -0.0195),
        (-0.0185,  0.0305),
        ( 0.0195,  0.0305),
    ] {
        b.add_mounting_hole(mx, pcb_top, mz, 0.0022, 0.00155);
    }

    // 2. ATmega328P DIP-28 seated in black DIP socket + 28 silver bent leads + Pin-1 notch
    let mcu_x = 0.0075;
    let mcu_z = 0.0085;
    b.add_box([mcu_x, pcb_top + 0.0014, mcu_z], [0.0044, 0.0014, 0.0182], [0.08, 0.08, 0.09, 1.0], 0.05, 0.72);
    b.add_box([mcu_x, pcb_top + 0.0034, mcu_z], [0.0037, 0.0013, 0.0176], [0.06, 0.06, 0.07, 1.0], 0.10, 0.48);
    // Pin-1 notch & dot
    b.add_cylinder_y([mcu_x, pcb_top + 0.00472, mcu_z - 0.0172], 0.0011, 0.00008, 12, [0.16, 0.16, 0.18, 1.0], 0.05, 0.6);
    for i in 0..14 {
        let pz = mcu_z - 0.0165 + (i as f32) * 0.00254;
        b.add_box([mcu_x - 0.0041, pcb_top + 0.0022, pz], [0.00045, 0.0016, 0.00032], solder, 0.90, 0.22);
        b.add_box([mcu_x + 0.0041, pcb_top + 0.0022, pz], [0.00045, 0.0016, 0.00032], solder, 0.90, 0.22);
    }

    // 3. ATmega16U2 QFP-32 USB interface IC + 16MHz metallic crystal
    let u2_x = -0.0075;
    let u2_z = -0.0145;
    b.add_box([u2_x, pcb_top + 0.00055, u2_z], [0.0028, 0.00055, 0.0028], [0.07, 0.07, 0.08, 1.0], 0.1, 0.45);
    for i in 0..8 {
        let off = -0.0021 + (i as f32) * 0.0006;
        b.add_box([u2_x - 0.0031, pcb_top + 0.0002, u2_z + off], [0.0003, 0.00018, 0.00016], solder, 0.9, 0.22);
        b.add_box([u2_x + 0.0031, pcb_top + 0.0002, u2_z + off], [0.0003, 0.00018, 0.00016], solder, 0.9, 0.22);
        b.add_box([u2_x + off, pcb_top + 0.0002, u2_z - 0.0031], [0.00016, 0.00018, 0.0003], solder, 0.9, 0.22);
        b.add_box([u2_x + off, pcb_top + 0.0002, u2_z + 0.0031], [0.00016, 0.00018, 0.0003], solder, 0.9, 0.22);
    }
    // 16MHz HC-49S aluminum crystal resonator
    b.add_box([-0.0045, pcb_top + 0.0015, -0.0035], [0.0022, 0.0015, 0.0048], [0.84, 0.86, 0.89, 1.0], 0.92, 0.18);

    // 4. Full-size USB-B Metallic Port (12mm x 11mm x 16mm) with dark cavity & white tongue
    let usbb_x = -0.0155;
    let usbb_z = -0.0265;
    b.add_box([usbb_x, pcb_top + 0.0054, usbb_z], [0.0060, 0.0054, 0.0080], [0.82, 0.84, 0.87, 1.0], 0.92, 0.20);
    b.add_box([usbb_x, pcb_top + 0.0054, usbb_z - 0.0079], [0.0046, 0.0040, 0.00025], [0.04, 0.04, 0.05, 1.0], 0.0, 0.9);
    b.add_box([usbb_x, pcb_top + 0.0054, usbb_z - 0.0068], [0.0022, 0.0015, 0.0014], [0.92, 0.92, 0.94, 1.0], 0.05, 0.45);

    // 5. DC Barrel Jack (2.1mm center-positive) with cylindrical front bore & metallic pin
    let dc_x = 0.0165;
    let dc_z = -0.0272;
    b.add_box([dc_x, pcb_top + 0.0052, dc_z], [0.0045, 0.0052, 0.0070], [0.07, 0.07, 0.08, 1.0], 0.05, 0.62);
    b.add_cylinder_y([dc_x, pcb_top + 0.0052, dc_z - 0.0070], 0.0032, 0.0003, 14, [0.02, 0.02, 0.03, 1.0], 0.0, 0.9);
    b.add_box([dc_x, pcb_top + 0.0052, dc_z - 0.0066], [0.0009, 0.0009, 0.0012], solder, 0.9, 0.2);

    // 6. Dual 47uF Aluminum Electrolytic Capacitors (cylindrical cans + black polarity caps)
    for &cz in &[-0.0155_f32, -0.0082_f32] {
        b.add_cylinder_y([0.0075, pcb_top + 0.0034, cz], 0.0030, 0.0064, 18, [0.82, 0.84, 0.88, 1.0], 0.90, 0.20);
        b.add_box([0.0075, pcb_top + 0.00035, cz], [0.0032, 0.00035, 0.0032], [0.07, 0.07, 0.08, 1.0], 0.05, 0.7);
        b.add_box([0.0056, pcb_top + 0.00662, cz], [0.0010, 0.00005, 0.0022], [0.06, 0.06, 0.07, 1.0], 0.05, 0.5);
    }

    // 7. ICSP 2x3 Male Gold Header (bottom center) + Reset Tactile Switch
    for ix in 0..3 {
        for iz in 0..2 {
            let px = -0.00254 + (ix as f32) * 0.00254;
            let pz = 0.0285 + (iz as f32) * 0.00254;
            b.add_box([px, pcb_top + 0.0012, pz], [0.0011, 0.0012, 0.0011], [0.06, 0.06, 0.07, 1.0], 0.05, 0.8);
            b.add_box([px, pcb_top + 0.0028, pz], [0.00032, 0.0020, 0.00032], gold, 0.94, 0.18);
        }
    }
    b.add_smd_tactile_switch([-0.0215, pcb_top + 0.00055, -0.0285], [0.92, 0.92, 0.94, 1.0]);

    // 8. Female Pin Header Strips (left & right) with recessed socket holes
    b.add_box([-0.0240, pcb_top + 0.0042, 0.0040], [0.0013, 0.0042, 0.0220], [0.07, 0.07, 0.08, 1.0], 0.05, 0.75);
    b.add_box([ 0.0240, pcb_top + 0.0042, 0.0040], [0.0013, 0.0042, 0.0220], [0.07, 0.07, 0.08, 1.0], 0.05, 0.75);
    for idx in 0..9 {
        let z = -0.014 + (idx as f32) * 0.0038;
        b.add_box([-0.0240, pcb_top + 0.00845, z], [0.00052, 0.00012, 0.00052], [0.015, 0.015, 0.02, 1.0], 0.0, 0.9);
    }
    for d in 0..=13 {
        let z = 0.022 - (d as f32) * 0.0028;
        b.add_box([0.0240, pcb_top + 0.00845, z], [0.00052, 0.00012, 0.00052], [0.015, 0.015, 0.02, 1.0], 0.0, 0.9);
    }

    b.finish()
}

/// Smooth 5mm Through-Hole LED replica with leads entering two adjacent 2.54mm perfboard holes (x = 0.0, x = +2.54mm).
pub fn build_led_glb(dome_color: [f32; 4]) -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let lead = [0.84, 0.86, 0.90, 1.0];
    // Leads extend from y = -1.4mm (inside perfboard hole) up to y = +4.8mm (LED base)
    b.add_box([0.0,     0.0017, 0.0], [0.00025, 0.0031, 0.00025], lead, 0.92, 0.18);
    b.add_box([0.00254, 0.0017, 0.0], [0.00025, 0.0031, 0.00025], lead, 0.92, 0.18);
    // Centered at x = +1.27mm between the two 2.54mm perfboard holes
    let cx = 0.00127;
    b.add_cylinder_y([cx, 0.0052, 0.0], 0.0028, 0.0009, 24, dome_color, 0.05, 0.20);
    b.add_cylinder_y([cx, 0.0080, 0.0], 0.00245, 0.0048, 24, dome_color, 0.05, 0.16);
    b.add_hemisphere_y([cx, 0.0104, 0.0], 0.00245, 10, 24, dome_color, 0.05, 0.14);
    b.finish()
}

/// Smooth 5mm RGB Common-Cathode LED with 4 leads entering 4 consecutive 2.54mm perfboard holes.
pub fn build_rgb_led_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let lead = [0.84, 0.86, 0.90, 1.0];
    for x in [-0.00254, 0.0, 0.00254, 0.00508] {
        b.add_box([x, 0.0017, 0.0], [0.00024, 0.0031, 0.00024], lead, 0.92, 0.18);
    }
    let cx = 0.00127;
    let frosted = [0.90, 0.93, 0.97, 1.0];
    b.add_cylinder_y([cx, 0.0052, 0.0], 0.0031, 0.0009, 24, frosted, 0.05, 0.25);
    b.add_cylinder_y([cx, 0.0080, 0.0], 0.00275, 0.0048, 24, frosted, 0.05, 0.22);
    b.add_hemisphere_y([cx, 0.0104, 0.0], 0.00275, 10, 24, frosted, 0.05, 0.20);
    b.finish()
}

/// 6x6mm Through-Hole Tactile Pushbutton with leads at exact 2-hole pitch (0.0 and +5.08mm).
pub fn build_button_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let metal = [0.80, 0.82, 0.86, 1.0];
    let cx = 0.00254;
    b.add_box([cx, 0.0022, 0.0], [0.0032, 0.0018, 0.0032], [0.10, 0.10, 0.12, 1.0], 0.08, 0.65);
    b.add_box([cx, 0.0041, 0.0], [0.0030, 0.00022, 0.0030], metal, 0.88, 0.22);
    for sx in [-0.0022, 0.0022] {
        for sz in [-0.0022, 0.0022] {
            b.add_cylinder_y([cx + sx, 0.0043, sz], 0.00042, 0.00024, 12, [0.08, 0.08, 0.10, 1.0], 0.05, 0.6);
        }
    }
    b.add_cylinder_y([cx, 0.0054, 0.0], 0.00175, 0.0022, 20, [0.86, 0.20, 0.18, 1.0], 0.08, 0.35);
    // Leads extending into perfboard holes at x=0 and x=+5.08mm
    b.add_box([0.0,     0.0003, 0.0], [0.00032, 0.0016, 0.00032], metal, 0.92, 0.2);
    b.add_box([0.00508, 0.0003, 0.0], [0.00032, 0.0016, 0.00032], metal, 0.92, 0.2);
    b.finish()
}

/// 1/4W Axial 220 Ohm Resistor spanning 4 perfboard holes (-5.08mm to +5.08mm).
pub fn build_resistor_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let lead = [0.84, 0.86, 0.90, 1.0];
    let ceramic = [0.85, 0.74, 0.54, 1.0];
    b.add_cylinder_x([0.0, 0.0026, 0.0], 0.00028, 0.0102, 12, lead, 0.92, 0.18);
    b.add_cylinder_y([-0.00508, 0.0007, 0.0], 0.00028, 0.0038, 12, lead, 0.92, 0.18);
    b.add_cylinder_y([ 0.00508, 0.0007, 0.0], 0.00028, 0.0038, 12, lead, 0.92, 0.18);
    b.add_cylinder_x([0.0, 0.0026, 0.0], 0.00105, 0.0046, 20, ceramic, 0.05, 0.55);
    b.add_cylinder_x([-0.0024, 0.0026, 0.0], 0.00122, 0.0014, 20, ceramic, 0.05, 0.55);
    b.add_cylinder_x([ 0.0024, 0.0026, 0.0], 0.00122, 0.0014, 20, ceramic, 0.05, 0.55);
    b.add_cylinder_x([-0.0016, 0.0026, 0.0], 0.00109, 0.00048, 20, [0.86, 0.12, 0.12, 1.0], 0.08, 0.38);
    b.add_cylinder_x([-0.0006, 0.0026, 0.0], 0.00109, 0.00048, 20, [0.86, 0.12, 0.12, 1.0], 0.08, 0.38);
    b.add_cylinder_x([ 0.0004, 0.0026, 0.0], 0.00109, 0.00048, 20, [0.42, 0.22, 0.08, 1.0], 0.08, 0.38);
    b.add_cylinder_x([ 0.0017, 0.0026, 0.0], 0.00109, 0.00048, 20, [0.88, 0.72, 0.20, 1.0], 0.88, 0.22);
    b.finish()
}

/// 0.96" OLED SSD1306 I2C Breakout Module with 4-pin header aligned to 2.54mm holes.
pub fn build_oled_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let pcb_top = 0.0016;
    let gold = [0.88, 0.72, 0.24, 1.0];
    b.add_box([0.00127, 0.0008, 0.0], [0.0135, 0.0008, 0.0135], [0.06, 0.22, 0.56, 1.0], 0.08, 0.58);
    for &(mx, mz) in &[(-0.010, -0.0112), (0.0125, -0.0112), (-0.010, 0.0112), (0.0125, 0.0112)] {
        b.add_mounting_hole(mx, pcb_top, mz, 0.0015, 0.00095);
    }
    b.add_box([0.00127, pcb_top + 0.00065, 0.0015], [0.0124, 0.00065, 0.0086], [0.03, 0.04, 0.06, 1.0], 0.25, 0.12);
    b.add_box([0.00127, pcb_top + 0.00132, 0.0012], [0.0108, 0.00004, 0.0056], [0.015, 0.025, 0.045, 1.0], 0.15, 0.08);
    b.add_box([0.00127, pcb_top + 0.00035, 0.0106], [0.0052, 0.00025, 0.0012], [0.76, 0.44, 0.14, 1.0], 0.4, 0.4);
    for x in [-0.00254, 0.0, 0.00254, 0.00508] {
        b.add_cylinder_y([x, pcb_top + 0.00004, -0.01016], 0.00092, 0.00008, 12, gold, 0.9, 0.22);
        b.add_box([x, pcb_top + 0.0012, -0.01016], [0.0011, 0.0012, 0.0011], [0.06, 0.06, 0.07, 1.0], 0.05, 0.8);
        b.add_box([x, pcb_top + 0.0028, -0.01016], [0.00032, 0.0020, 0.00032], gold, 0.94, 0.18);
    }
    b.finish()
}

/// SG90 9g Micro Servo replica with 3-pin Dupont header aligned to 2.54mm holes.
pub fn build_servo_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let blue = [0.10, 0.40, 0.84, 1.0];
    let white = [0.94, 0.94, 0.96, 1.0];
    let gold = [0.88, 0.72, 0.24, 1.0];
    b.add_box([0.0, 0.0082, 0.0], [0.0112, 0.0082, 0.0061], blue, 0.08, 0.30);
    b.add_box([0.0, 0.0115, 0.0], [0.0160, 0.0011, 0.0061], blue, 0.08, 0.30);
    b.add_cylinder_y([-0.0052, 0.0178, 0.0], 0.0058, 0.0032, 24, blue, 0.08, 0.28);
    b.add_cylinder_y([ 0.0010, 0.0173, 0.0], 0.0028, 0.0022, 18, blue, 0.08, 0.28);
    b.add_cylinder_y([-0.0052, 0.0202, 0.0], 0.0022, 0.0022, 18, white, 0.05, 0.35);
    for x in [-0.00254, 0.0, 0.00254] {
        b.add_box([x, 0.0018, 0.00762], [0.00035, 0.0018, 0.00035], gold, 0.92, 0.2);
    }
    b.finish()
}

/// 10k Ohm Rotary Potentiometer (blue trimmer/panel body + metallic shaft + 3 pins at 2.54mm pitch).
pub fn build_potentiometer_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let metal = [0.82, 0.84, 0.88, 1.0];
    b.add_box([0.0, 0.0046, 0.0], [0.0048, 0.0046, 0.0048], [0.12, 0.36, 0.78, 1.0], 0.08, 0.45);
    b.add_cylinder_y([0.0, 0.0108, 0.0], 0.0034, 0.0032, 20, metal, 0.88, 0.22);
    b.add_cylinder_y([0.0, 0.0165, 0.0], 0.0026, 0.0084, 20, [0.12, 0.12, 0.14, 1.0], 0.1, 0.5);
    b.add_box([0.0, 0.0208, 0.0014], [0.0004, 0.0002, 0.0010], [0.95, 0.95, 0.95, 1.0], 0.0, 0.5);
    for x in [-0.00254, 0.0, 0.00254] {
        b.add_box([x, 0.0005, 0.00508], [0.00032, 0.0018, 0.00032], metal, 0.92, 0.2);
    }
    b.finish()
}

/// 12mm Active Piezo Buzzer (black cylindrical housing + sound port + 2 pins at 5.08mm pitch).
pub fn build_buzzer_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let metal = [0.84, 0.86, 0.90, 1.0];
    let cx = 0.00254;
    b.add_cylinder_y([cx, 0.0048, 0.0], 0.0060, 0.0092, 28, [0.07, 0.07, 0.08, 1.0], 0.08, 0.42);
    b.add_cylinder_y([cx, 0.00945, 0.0], 0.0018, 0.0002, 18, [0.72, 0.62, 0.22, 1.0], 0.88, 0.25);
    b.add_box([0.0,     0.0003, 0.0], [0.00032, 0.0016, 0.00032], metal, 0.92, 0.2);
    b.add_box([0.00508, 0.0003, 0.0], [0.00032, 0.0016, 0.00032], metal, 0.92, 0.2);
    b.finish()
}

/// DHT22 Digital Temperature & Humidity Sensor (white louvered body + 3 pins at 2.54mm pitch).
pub fn build_dht22_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let white = [0.92, 0.93, 0.95, 1.0];
    let metal = [0.84, 0.86, 0.90, 1.0];
    b.add_box([0.0, 0.0085, 0.0], [0.0075, 0.0075, 0.0038], white, 0.05, 0.42);
    for row in 0..4 {
        let y = 0.0055 + row as f32 * 0.0022;
        b.add_box([0.0, y, 0.00385], [0.0056, 0.0005, 0.00012], [0.16, 0.18, 0.20, 1.0], 0.0, 0.8);
    }
    for x in [-0.00254, 0.0, 0.00254] {
        b.add_box([x, 0.0008, 0.0], [0.00030, 0.0022, 0.00030], metal, 0.92, 0.2);
    }
    b.finish()
}

/// HC-SR04 Ultrasonic Distance Sensor (blue PCB + dual metallic cylinders + 4 pins at 2.54mm pitch).
pub fn build_hcsr04_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let blue = [0.06, 0.28, 0.62, 1.0];
    let metal = [0.84, 0.86, 0.90, 1.0];
    let cx = 0.00127;
    b.add_box([cx, 0.0110, 0.0], [0.0220, 0.0100, 0.0008], blue, 0.1, 0.55);
    // Dual metallic ultrasonic transducer barrels facing +Z
    for sx in [-0.0125, 0.0125] {
        b.add_box([cx + sx, 0.0110, 0.0062], [0.0074, 0.0074, 0.0056], metal, 0.90, 0.22);
        b.add_box([cx + sx, 0.0110, 0.0119], [0.0060, 0.0060, 0.0002], [0.15, 0.16, 0.18, 1.0], 0.4, 0.5);
    }
    for x in [-0.00254, 0.0, 0.00254, 0.00508] {
        b.add_box([x, 0.0008, 0.0], [0.00032, 0.0022, 0.00032], [0.88, 0.72, 0.24, 1.0], 0.92, 0.2);
    }
    b.finish()
}

/// 5V Relay Module (SRD-05VDC blue cube + green screw terminal + 3-pin header at 2.54mm pitch).
pub fn build_relay_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    let pcb_top = 0.0016;
    let gold = [0.88, 0.72, 0.24, 1.0];
    b.add_box([0.0, 0.0008, 0.0], [0.0130, 0.0008, 0.0170], [0.08, 0.18, 0.42, 1.0], 0.1, 0.6);
    // Blue SRD-05VDC relay cube
    b.add_box([0.0, pcb_top + 0.0078, -0.0010], [0.0078, 0.0078, 0.0095], [0.08, 0.46, 0.88, 1.0], 0.08, 0.35);
    // Green 3-way screw terminal block
    b.add_box([0.0, pcb_top + 0.0046, -0.0135], [0.0078, 0.0046, 0.0034], [0.12, 0.54, 0.22, 1.0], 0.08, 0.5);
    for sx in [-0.0050, 0.0, 0.0050] {
        b.add_cylinder_y([sx, pcb_top + 0.0094, -0.0135], 0.0016, 0.0004, 12, [0.82, 0.84, 0.88, 1.0], 0.9, 0.22);
    }
    for x in [-0.00254, 0.0, 0.00254] {
        b.add_box([x, pcb_top + 0.0016, 0.0127], [0.00035, 0.0022, 0.00035], gold, 0.92, 0.2);
    }
    b.finish()
}

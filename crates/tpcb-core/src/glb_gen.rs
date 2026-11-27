use serde_json::json;

#[derive(Clone)]
struct BoxPart {
    min: [f32; 3],
    max: [f32; 3],
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
}

/// Builds a valid, spec-compliant binary glTF 2.0 (`.glb`) file from declarative box primitives.
/// Every primitive has exact `POSITION`, `NORMAL`, `INDICES`, and PBR `pbrMetallicRoughness`.
pub struct GlbBuilder {
    parts: Vec<BoxPart>,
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
        half_extents: [f32; 3],
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
    ) -> &mut Self {
        self.parts.push(BoxPart {
            min: [
                center[0] - half_extents[0],
                center[1] - half_extents[1],
                center[2] - half_extents[2],
            ],
            max: [
                center[0] + half_extents[0],
                center[1] + half_extents[1],
                center[2] + half_extents[2],
            ],
            color,
            metallic,
            roughness,
        });
        self
    }

    pub fn finish(&self) -> Vec<u8> {
        let mut bin = Vec::<u8>::new();
        let mut buffer_views = Vec::new();
        let mut accessors = Vec::new();
        let mut materials = Vec::new();
        let mut primitives = Vec::new();

        for (mat_idx, part) in self.parts.iter().enumerate() {
            let [x0, y0, z0] = part.min;
            let [x1, y1, z1] = part.max;

            // 6 faces * 4 vertices = 24 vertices
            let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
                // +Y (top)
                (
                    [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
                    [0.0, 1.0, 0.0],
                ),
                // -Y (bottom)
                (
                    [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
                    [0.0, -1.0, 0.0],
                ),
                // +Z (front)
                (
                    [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
                    [0.0, 0.0, 1.0],
                ),
                // -Z (back)
                (
                    [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
                    [0.0, 0.0, -1.0],
                ),
                // +X (right)
                (
                    [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
                    [1.0, 0.0, 0.0],
                ),
                // -X (left)
                (
                    [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
                    [-1.0, 0.0, 0.0],
                ),
            ];

            let mut positions = Vec::with_capacity(24);
            let mut normals = Vec::with_capacity(24);
            let mut indices = Vec::<u16>::with_capacity(36);

            for (face_idx, (verts, norm)) in faces.iter().enumerate() {
                let base = (face_idx * 4) as u16;
                for v in verts {
                    positions.push(*v);
                    normals.push(*norm);
                }
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }

            // Positions BufferView
            pad4(&mut bin, 0);
            let pos_offset = bin.len();
            for p in &positions {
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
                "count": 24,
                "type": "VEC3",
                "min": part.min,
                "max": part.max
            }));

            // Normals BufferView
            pad4(&mut bin, 0);
            let norm_offset = bin.len();
            for n in &normals {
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
                "count": 24,
                "type": "VEC3"
            }));

            // Indices BufferView
            pad4(&mut bin, 0);
            let idx_offset = bin.len();
            for idx in &indices {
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
                "count": 36,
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
                "generator": "T-PCB Procedural GLB Builder"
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
        // GLB Header: magic "glTF" (0x46546C67), version 2, total length
        glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());

        // JSON Chunk (0x4E4F534A)
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);

        // BIN Chunk (0x004E4942)
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        glb
    }
}

fn pad4(buf: &mut Vec<u8>, pad_byte: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(pad_byte);
    }
}

pub fn build_esp32_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    // Matte dark charcoal PCB (28mm x 52mm)
    b.add_box([0.0, 0.0008, 0.0], [0.014, 0.0008, 0.026], [0.11, 0.13, 0.16, 1.0], 0.1, 0.75);
    // ESP-WROOM-32 RF metal shield + PCB antenna
    b.add_box([0.0, 0.0030, -0.011], [0.009, 0.0016, 0.008], [0.78, 0.80, 0.83, 1.0], 0.85, 0.25);
    b.add_box([0.0, 0.0018, -0.022], [0.009, 0.0004, 0.0032], [0.08, 0.09, 0.10, 1.0], 0.2, 0.6);
    // Gold antenna trace accent
    b.add_box([0.0, 0.0023, -0.022], [0.007, 0.00015, 0.0015], [0.88, 0.72, 0.22, 1.0], 0.9, 0.2);
    // CP2102 UART bridge chip & LDO regulator
    b.add_box([0.0, 0.0021, 0.008], [0.0028, 0.0006, 0.0028], [0.09, 0.09, 0.11, 1.0], 0.1, 0.5);
    b.add_box([-0.005, 0.0022, 0.014], [0.0022, 0.0008, 0.0016], [0.10, 0.10, 0.12, 1.0], 0.1, 0.5);
    // Micro-USB port at front (+Z)
    b.add_box([0.0, 0.0026, 0.0245], [0.0040, 0.0014, 0.0028], [0.76, 0.78, 0.82, 1.0], 0.9, 0.2);
    // BOOT & EN tactile buttons
    b.add_box([-0.0075, 0.0023, 0.021], [0.0018, 0.0007, 0.0014], [0.80, 0.80, 0.82, 1.0], 0.6, 0.35);
    b.add_box([0.0075, 0.0023, 0.021], [0.0018, 0.0007, 0.0014], [0.80, 0.80, 0.82, 1.0], 0.6, 0.35);
    // Black plastic pin header strips (left & right)
    b.add_box([-0.0127, 0.0026, 0.0], [0.0012, 0.0012, 0.021], [0.08, 0.08, 0.09, 1.0], 0.05, 0.8);
    b.add_box([0.0127, 0.0026, 0.0], [0.0012, 0.0012, 0.021], [0.08, 0.08, 0.09, 1.0], 0.05, 0.8);
    // Gold header pins (15 per side, 2.54mm pitch)
    for i in -7..=7 {
        let z = (i as f32) * 0.00254;
        b.add_box([-0.0127, 0.0042, z], [0.00038, 0.0016, 0.00038], [0.92, 0.76, 0.24, 1.0], 0.92, 0.2);
        b.add_box([0.0127, 0.0042, z], [0.00038, 0.0016, 0.00038], [0.92, 0.76, 0.24, 1.0], 0.92, 0.2);
    }
    b.finish()
}

pub fn build_arduino_uno_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    // Classic Arduino Teal PCB (53mm x 68mm)
    b.add_box([0.0, 0.0008, 0.0], [0.0265, 0.0008, 0.034], [0.02, 0.42, 0.46, 1.0], 0.1, 0.65);
    // ATmega328P DIP-28 IC
    b.add_box([0.006, 0.0030, 0.008], [0.0045, 0.0016, 0.017], [0.09, 0.09, 0.10, 1.0], 0.1, 0.55);
    // Silver USB-B connector & black DC Barrel Jack
    b.add_box([-0.016, 0.0060, -0.026], [0.006, 0.0050, 0.008], [0.80, 0.82, 0.85, 1.0], 0.9, 0.22);
    b.add_box([0.016, 0.0055, -0.027], [0.0045, 0.0045, 0.007], [0.08, 0.08, 0.09, 1.0], 0.1, 0.6);
    // 16 MHz crystal
    b.add_box([-0.005, 0.0026, -0.004], [0.0025, 0.0012, 0.005], [0.82, 0.84, 0.86, 1.0], 0.88, 0.2);
    // Female headers left & right
    b.add_box([-0.024, 0.0045, 0.004], [0.0014, 0.0032, 0.022], [0.07, 0.07, 0.08, 1.0], 0.05, 0.8);
    b.add_box([0.024, 0.0045, 0.004], [0.0014, 0.0032, 0.022], [0.07, 0.07, 0.08, 1.0], 0.05, 0.8);
    b.finish()
}

pub fn build_led_glb(dome_color: [f32; 4]) -> Vec<u8> {
    let mut b = GlbBuilder::new();
    // Silver leads
    b.add_box([-0.00127, 0.0022, 0.0], [0.00028, 0.0022, 0.00028], [0.82, 0.84, 0.88, 1.0], 0.9, 0.2);
    b.add_box([0.00127, 0.0022, 0.0], [0.00028, 0.0022, 0.00028], [0.82, 0.84, 0.88, 1.0], 0.9, 0.2);
    // LED flange + body + rounded-stepped dome
    b.add_box([0.0, 0.0046, 0.0], [0.0029, 0.0005, 0.0029], dome_color, 0.05, 0.25);
    b.add_box([0.0, 0.0072, 0.0], [0.0025, 0.0024, 0.0025], dome_color, 0.05, 0.20);
    b.add_box([0.0, 0.0102, 0.0], [0.0018, 0.0009, 0.0018], dome_color, 0.05, 0.18);
    b.finish()
}

pub fn build_rgb_led_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    for x in [-0.00381, -0.00127, 0.00127, 0.00381] {
        b.add_box([x, 0.0022, 0.0], [0.00025, 0.0022, 0.00025], [0.82, 0.84, 0.88, 1.0], 0.9, 0.2);
    }
    b.add_box([0.0, 0.0046, 0.0], [0.0046, 0.0005, 0.0030], [0.88, 0.92, 0.96, 1.0], 0.05, 0.22);
    b.add_box([0.0, 0.0074, 0.0], [0.0040, 0.0024, 0.0026], [0.90, 0.94, 0.98, 1.0], 0.05, 0.18);
    b.add_box([0.0, 0.0103, 0.0], [0.0028, 0.0008, 0.0018], [0.94, 0.96, 1.0, 1.0], 0.05, 0.15);
    b.finish()
}

pub fn build_button_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    // 6x6mm tactile housing
    b.add_box([0.0, 0.0022, 0.0], [0.0035, 0.0018, 0.0035], [0.12, 0.12, 0.14, 1.0], 0.1, 0.7);
    // Silver top plate
    b.add_box([0.0, 0.0041, 0.0], [0.0033, 0.0002, 0.0033], [0.78, 0.80, 0.83, 1.0], 0.85, 0.25);
    // Red plunger cap
    b.add_box([0.0, 0.0052, 0.0], [0.0018, 0.0010, 0.0018], [0.88, 0.22, 0.20, 1.0], 0.1, 0.4);
    // Pins
    b.add_box([-0.00254, 0.0008, 0.0], [0.0004, 0.0008, 0.0004], [0.85, 0.85, 0.88, 1.0], 0.9, 0.2);
    b.add_box([0.00254, 0.0008, 0.0], [0.0004, 0.0008, 0.0004], [0.85, 0.85, 0.88, 1.0], 0.9, 0.2);
    b.finish()
}

pub fn build_resistor_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    // Axial leads
    b.add_box([0.0, 0.0025, 0.0], [0.0055, 0.00025, 0.00025], [0.82, 0.84, 0.88, 1.0], 0.9, 0.2);
    b.add_box([-0.00508, 0.0012, 0.0], [0.00025, 0.0012, 0.00025], [0.82, 0.84, 0.88, 1.0], 0.9, 0.2);
    b.add_box([0.00508, 0.0012, 0.0], [0.00025, 0.0012, 0.00025], [0.82, 0.84, 0.88, 1.0], 0.9, 0.2);
    // Beige body + 220 Ohm color bands (Red-Red-Brown-Gold)
    b.add_box([0.0, 0.0025, 0.0], [0.0032, 0.0011, 0.0011], [0.85, 0.74, 0.54, 1.0], 0.05, 0.6);
    b.add_box([-0.0016, 0.0025, 0.0], [0.0003, 0.00118, 0.00118], [0.85, 0.12, 0.12, 1.0], 0.1, 0.4);
    b.add_box([-0.0005, 0.0025, 0.0], [0.0003, 0.00118, 0.00118], [0.85, 0.12, 0.12, 1.0], 0.1, 0.4);
    b.add_box([0.0006, 0.0025, 0.0], [0.0003, 0.00118, 0.00118], [0.42, 0.22, 0.08, 1.0], 0.1, 0.4);
    b.add_box([0.0019, 0.0025, 0.0], [0.0003, 0.00118, 0.00118], [0.88, 0.72, 0.18, 1.0], 0.85, 0.25);
    b.finish()
}

pub fn build_oled_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    // Blue breakout PCB (27mm x 27mm)
    b.add_box([0.0, 0.0008, 0.0], [0.0135, 0.0008, 0.0135], [0.08, 0.24, 0.58, 1.0], 0.1, 0.6);
    // Dark OLED glass panel
    b.add_box([0.0, 0.0022, 0.0015], [0.0122, 0.0007, 0.0085], [0.04, 0.05, 0.07, 1.0], 0.3, 0.15);
    // 4 header pins (GND, VCC, SCL, SDA)
    for (i, x) in [-0.00381, -0.00127, 0.00127, 0.00381].into_iter().enumerate() {
        let _ = i;
        b.add_box([x, 0.0032, -0.011], [0.00038, 0.0018, 0.00038], [0.92, 0.76, 0.24, 1.0], 0.9, 0.2);
    }
    b.finish()
}

pub fn build_servo_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();
    // Translucent blue SG90 body (22mm x 12mm x 22mm)
    b.add_box([0.0, 0.008, 0.0], [0.011, 0.008, 0.006], [0.12, 0.42, 0.86, 1.0], 0.1, 0.35);
    // Mounting flange
    b.add_box([0.0, 0.011, 0.0], [0.0155, 0.0012, 0.006], [0.12, 0.42, 0.86, 1.0], 0.1, 0.35);
    // Gearbox cylinder boss + white servo horn
    b.add_box([-0.005, 0.0175, 0.0], [0.005, 0.0018, 0.005], [0.14, 0.45, 0.90, 1.0], 0.1, 0.35);
    b.add_box([-0.001, 0.0202, 0.0], [0.009, 0.0008, 0.0022], [0.94, 0.94, 0.96, 1.0], 0.05, 0.4);
    // 3 connection pins
    for x in [-0.00254, 0.0, 0.00254] {
        b.add_box([x, 0.002, 0.0085], [0.0004, 0.0015, 0.0004], [0.90, 0.75, 0.22, 1.0], 0.9, 0.2);
    }
    b.finish()
}

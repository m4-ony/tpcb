use std::f32::consts::TAU;
use glam::{Mat4, Quat, Vec3};

use crate::mesh::{CpuMesh, Vertex3D};

/// Builds a high-detail 1:1 procedural CAD `(pcb_top_uv_mesh, components_hardware_mesh)` pair.
/// Separating the UV-mapped PCB top silkscreen quad from the 3D SMD/THT hardware components
/// lets the 1024x1024 silkscreen & copper trace texture render with razor-sharp clarity!
pub fn build_board_meshes(board_id: &str) -> (CpuMesh, CpuMesh) {
    let hw = match board_id {
        "arduino-uno" => build_arduino_uno(),
        "arduino-nano" => build_arduino_nano(),
        "rp2040-pico" => build_rp2040_pico(),
        "stm32-bluepill" => build_stm32_bluepill(),
        "waveshare-rp2040-zero" => build_waveshare_rp2040_zero(),
        _ => build_esp32_devkit(),
    };
    let (hx, hz) = match board_id {
        "arduino-uno" => (0.0265, 0.0342),
        "arduino-nano" => (0.0091, 0.0224),
        "rp2040-pico" => (0.0104, 0.0254),
        "stm32-bluepill" => (0.0113, 0.0264),
        "waveshare-rp2040-zero" => (0.0082, 0.0115),
        _ => (0.0139, 0.0257),
    };
    let pcb_top_quad = build_uv_pcb_top_quad(hx, hz, 0.00163);
    (pcb_top_quad, hw)
}

pub fn build_board_mesh(board_id: &str) -> CpuMesh {
    let (mut top, hw) = build_board_meshes(board_id);
    top.append_transformed(&hw, Mat4::IDENTITY, None);
    top
}

fn build_uv_pcb_top_quad(hx: f32, hz: f32, y: f32) -> CpuMesh {
    let mut m = CpuMesh::default();
    let verts = [
        ([-hx, y,  hz], [0.0, 1.0]),
        ([ hx, y,  hz], [1.0, 1.0]),
        ([ hx, y, -hz], [1.0, 0.0]),
        ([-hx, y, -hz], [0.0, 0.0]),
    ];
    for (pos, uv) in verts {
        m.vertices.push(Vertex3D {
            pos,
            normal: [0.0, 1.0, 0.0],
            color: [1.0, 1.0, 1.0, 1.0],
            pbr: [0.06, 0.52, 0.0, 0.0],
            uv,
        });
    }
    m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    m
}

/// Builds a high-detail procedural CAD mesh for any supported interactive component.
pub fn build_component_mesh(comp_id: &str, pressed: bool) -> CpuMesh {
    match comp_id {
        "led-red" => build_led([0.92, 0.14, 0.14, 1.0]),
        "led-green" => build_led([0.14, 0.85, 0.26, 1.0]),
        "led-blue" => build_led([0.16, 0.42, 0.95, 1.0]),
        "led-yellow" => build_led([0.95, 0.78, 0.12, 1.0]),
        "led-rgb" => build_rgb_led(),
        "button" => build_button(pressed),
        "joystick-ky023" => build_joystick(pressed),
        "resistor-220" => build_resistor(),
        "oled-ssd1306" => build_oled(),
        "servo-sg90" => build_servo(),
        "potentiometer-10k" => build_potentiometer(),
        "buzzer-piezo" => build_buzzer(),
        "dht22" => build_dht22(),
        "hcsr04" => build_hcsr04(),
        "relay-5v" => build_relay(),
        "bme280" => build_bme_bmp_module([0.36, 0.14, 0.56, 1.0], true),
        "bmp280" => build_bme_bmp_module([0.18, 0.18, 0.62, 1.0], false),
        "ds18b20" => build_to92_sensor([0.10, 0.10, 0.12, 1.0]),
        "pir-hcsr501" => build_pir_hcsr501(),
        "mpu6050" => build_mpu6050(),
        "ldr-photoresistor" => build_ldr_module(),
        "bh1750" => build_bh1750(),
        "vl53l0x" => build_vl53l0x(),
        "mq2-gas" => build_mq_gas_module([0.74, 0.76, 0.80, 1.0], 0.0078),
        "mq135-air" => build_mq_gas_module([0.52, 0.58, 0.66, 1.0], 0.0085),
        "sound-ky038" => build_sound_ky038(),
        "ir-obstacle-fc51" => build_ir_obstacle(),
        "soil-moisture" => build_soil_moisture(),
        "rain-drop" => build_rain_drop(),
        "hall-a3144" => build_to92_sensor([0.16, 0.17, 0.20, 1.0]),
        "ds3231-rtc" => build_ds3231_rtc(),
        _ => build_led([0.9, 0.2, 0.2, 1.0]),
    }
}

#[allow(clippy::too_many_arguments)]
fn append_cylinder_y(
    m: &mut CpuMesh,
    center: Vec3,
    radius: f32,
    height: f32,
    segments: usize,
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
) {
    let segs = segments.max(8);
    let y0 = center.y - height * 0.5;
    let y1 = center.y + height * 0.5;
    let pbr = [metallic, roughness, 0.0, 0.0];

    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let base = m.vertices.len() as u32;

        m.vertices.push(Vertex3D { pos: [center.x + radius * c0, y0, center.z + radius * s0], normal: [c0, 0.0, s0], color, pbr, uv: [0.5, 0.5] });
        m.vertices.push(Vertex3D { pos: [center.x + radius * c1, y0, center.z + radius * s1], normal: [c1, 0.0, s1], color, pbr, uv: [0.5, 0.5] });
        m.vertices.push(Vertex3D { pos: [center.x + radius * c1, y1, center.z + radius * s1], normal: [c1, 0.0, s1], color, pbr, uv: [0.5, 0.5] });
        m.vertices.push(Vertex3D { pos: [center.x + radius * c0, y1, center.z + radius * s0], normal: [c0, 0.0, s0], color, pbr, uv: [0.5, 0.5] });
        // Outward-facing CCW winding around +Y (since +X x +Z = -Y, increasing angle goes clockwise from +Y)
        m.indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }

    let top_c = m.vertices.len() as u32;
    m.vertices.push(Vertex3D { pos: [center.x, y1, center.z], normal: [0.0, 1.0, 0.0], color, pbr, uv: [0.5, 0.5] });
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * TAU;
        m.vertices.push(Vertex3D { pos: [center.x + radius * a.cos(), y1, center.z + radius * a.sin()], normal: [0.0, 1.0, 0.0], color, pbr, uv: [0.5, 0.5] });
    }
    for i in 0..segs {
        let cur = top_c + 1 + i as u32;
        let nxt = top_c + 1 + ((i + 1) % segs) as u32;
        m.indices.extend_from_slice(&[top_c, nxt, cur]);
    }

    let bot_c = m.vertices.len() as u32;
    m.vertices.push(Vertex3D { pos: [center.x, y0, center.z], normal: [0.0, -1.0, 0.0], color, pbr, uv: [0.5, 0.5] });
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * TAU;
        m.vertices.push(Vertex3D { pos: [center.x + radius * a.cos(), y0, center.z + radius * a.sin()], normal: [0.0, -1.0, 0.0], color, pbr, uv: [0.5, 0.5] });
    }
    for i in 0..segs {
        let cur = bot_c + 1 + i as u32;
        let nxt = bot_c + 1 + ((i + 1) % segs) as u32;
        m.indices.extend_from_slice(&[bot_c, cur, nxt]);
    }
}

#[allow(clippy::too_many_arguments)]
fn append_cylinder_x(
    m: &mut CpuMesh,
    center: Vec3,
    radius: f32,
    length: f32,
    segments: usize,
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
) {
    let mut tmp = CpuMesh::default();
    append_cylinder_y(&mut tmp, Vec3::ZERO, radius, length, segments, color, metallic, roughness);
    let mat = Mat4::from_rotation_translation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2), center);
    m.append_transformed(&tmp, mat, None);
}

#[allow(clippy::too_many_arguments)]
fn append_cylinder_z(
    m: &mut CpuMesh,
    center: Vec3,
    radius: f32,
    length: f32,
    segments: usize,
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
) {
    let mut tmp = CpuMesh::default();
    append_cylinder_y(&mut tmp, Vec3::ZERO, radius, length, segments, color, metallic, roughness);
    let mat = Mat4::from_rotation_translation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), center);
    m.append_transformed(&tmp, mat, None);
}

#[allow(clippy::too_many_arguments)]
fn append_hemisphere_y(
    m: &mut CpuMesh,
    base_center: Vec3,
    radius: f32,
    stacks: usize,
    slices: usize,
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
) {
    let base = m.vertices.len() as u32;
    let pbr = [metallic, roughness, 0.0, 0.0];
    for st in 0..=stacks {
        let phi = (st as f32 / stacks as f32) * (TAU * 0.25);
        let y = phi.sin();
        let rr = phi.cos();
        for sl in 0..=slices {
            let theta = (sl as f32 / slices as f32) * TAU;
            let x = rr * theta.cos();
            let z = rr * theta.sin();
            m.vertices.push(Vertex3D {
                pos: [base_center.x + radius * x, base_center.y + radius * y, base_center.z + radius * z],
                normal: [x, y, z],
                color,
                pbr,
                uv: [0.5, 0.5],
            });
        }
    }
    let stride = (slices + 1) as u32;
    for st in 0..stacks as u32 {
        for sl in 0..slices as u32 {
            let a = base + st * stride + sl;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            // Outward-facing CCW winding
            m.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    // Close hemisphere base so it is a solid manifold even when viewed from underneath
    let bot_c = m.vertices.len() as u32;
    m.vertices.push(Vertex3D {
        pos: [base_center.x, base_center.y, base_center.z],
        normal: [0.0, -1.0, 0.0],
        color,
        pbr,
        uv: [0.5, 0.5],
    });
    for sl in 0..slices {
        let theta = (sl as f32 / slices as f32) * TAU;
        m.vertices.push(Vertex3D {
            pos: [
                base_center.x + radius * theta.cos(),
                base_center.y,
                base_center.z + radius * theta.sin(),
            ],
            normal: [0.0, -1.0, 0.0],
            color,
            pbr,
            uv: [0.5, 0.5],
        });
    }
    for sl in 0..slices {
        let cur = bot_c + 1 + sl as u32;
        let nxt = bot_c + 1 + ((sl + 1) % slices) as u32;
        m.indices.extend_from_slice(&[bot_c, cur, nxt]);
    }
}

fn append_mounting_hole(m: &mut CpuMesh, x: f32, y_top: f32, z: f32, outer_r: f32, inner_r: f32) {
    append_cylinder_y(m, Vec3::new(x, y_top + 0.00004, z), outer_r, 0.00008, 18, [0.88, 0.74, 0.28, 1.0], 0.9, 0.22);
    append_cylinder_y(m, Vec3::new(x, y_top + 0.00006, z), inner_r, 0.00010, 18, [0.03, 0.03, 0.04, 1.0], 0.0, 0.9);
}

fn append_smd_0603(m: &mut CpuMesh, c: Vec3, rot90: bool, is_cap: bool) {
    let body = if is_cap { [0.64, 0.48, 0.30, 1.0] } else { [0.08, 0.08, 0.09, 1.0] };
    let solder = [0.82, 0.84, 0.88, 1.0];
    if !rot90 {
        m.append_box(c, Vec3::new(0.00055, 0.00028, 0.00040), body, 0.1, 0.45, 0.0);
        m.append_box(c - Vec3::X * 0.00065, Vec3::new(0.00022, 0.00030, 0.00042), solder, 0.9, 0.22, 0.0);
        m.append_box(c + Vec3::X * 0.00065, Vec3::new(0.00022, 0.00030, 0.00042), solder, 0.9, 0.22, 0.0);
    } else {
        m.append_box(c, Vec3::new(0.00040, 0.00028, 0.00055), body, 0.1, 0.45, 0.0);
        m.append_box(c - Vec3::Z * 0.00065, Vec3::new(0.00042, 0.00030, 0.00022), solder, 0.9, 0.22, 0.0);
        m.append_box(c + Vec3::Z * 0.00065, Vec3::new(0.00042, 0.00030, 0.00022), solder, 0.9, 0.22, 0.0);
    }
}

fn append_smd_tactile(m: &mut CpuMesh, c: Vec3, cap_color: [f32; 4]) {
    m.append_box(c, Vec3::new(0.0020, 0.00055, 0.0014), [0.88, 0.87, 0.82, 1.0], 0.05, 0.55, 0.0);
    m.append_box(c + Vec3::Y * 0.00048, Vec3::new(0.0018, 0.00018, 0.00125), [0.78, 0.80, 0.84, 1.0], 0.88, 0.24, 0.0);
    append_cylinder_y(m, c + Vec3::Y * 0.0009, 0.00072, 0.00075, 16, cap_color, 0.05, 0.4);
    let solder = [0.82, 0.84, 0.88, 1.0];
    for sx in [-0.0022, 0.0022] {
        for sz in [-0.0009, 0.0009] {
            m.append_box(c + Vec3::new(sx, -0.00028, sz), Vec3::new(0.00032, 0.00018, 0.00022), solder, 0.9, 0.22, 0.0);
        }
    }
}

fn append_qfn_ic(m: &mut CpuMesh, center: Vec3, half: f32, height: f32, pins_per_side: usize, rot_deg: f32) {
    let mut tmp = CpuMesh::default();
    let solder = [0.84, 0.86, 0.89, 1.0];
    // Beveled dark epoxy IC body (base + chamfered top cap + laser mark bar + Pin-1 dimple)
    tmp.append_box(Vec3::new(0.0, height * 0.42, 0.0), Vec3::new(half, height * 0.42, half), [0.055, 0.055, 0.065, 1.0], 0.12, 0.44, 0.0);
    tmp.append_box(Vec3::new(0.0, height * 0.90, 0.0), Vec3::new(half * 0.94, height * 0.10, half * 0.94), [0.07, 0.07, 0.08, 1.0], 0.12, 0.38, 0.0);
    tmp.append_box(Vec3::new(0.0, height + 0.00002, -half * 0.15), Vec3::new(half * 0.58, 0.00002, half * 0.10), [0.42, 0.44, 0.48, 1.0], 0.1, 0.5, 0.0);
    tmp.append_box(Vec3::new(-half * 0.12, height + 0.00002, half * 0.18), Vec3::new(half * 0.42, 0.00002, half * 0.07), [0.36, 0.38, 0.42, 1.0], 0.1, 0.5, 0.0);
    append_cylinder_y(&mut tmp, Vec3::new(-half * 0.68, height + 0.00003, -half * 0.68), half * 0.11, 0.00004, 12, [0.75, 0.75, 0.78, 1.0], 0.0, 0.6);

    // 3-segment Gull-Wing IC leads (shoulder + vertical leg + solder foot on gold pad)
    let span = half * 1.66;
    let step = span / (pins_per_side.max(2) - 1) as f32;
    for i in 0..pins_per_side {
        let off = -span * 0.5 + (i as f32) * step;
        for s in [-1.0_f32, 1.0] {
            // Left / Right gull-wing leads
            tmp.append_box(Vec3::new(s * (half + 0.00016), height * 0.45, off), Vec3::new(0.00018, 0.00008, 0.00013), solder, 0.92, 0.18, 0.0);
            tmp.append_box(Vec3::new(s * (half + 0.00030), height * 0.24, off), Vec3::new(0.00009, height * 0.22, 0.00013), solder, 0.92, 0.18, 0.0);
            tmp.append_box(Vec3::new(s * (half + 0.00048), 0.00009, off), Vec3::new(0.00024, 0.00009, 0.00015), solder, 0.92, 0.18, 0.0);
            // Front / Back gull-wing leads
            tmp.append_box(Vec3::new(off, height * 0.45, s * (half + 0.00016)), Vec3::new(0.00013, 0.00008, 0.00018), solder, 0.92, 0.18, 0.0);
            tmp.append_box(Vec3::new(off, height * 0.24, s * (half + 0.00030)), Vec3::new(0.00013, height * 0.22, 0.00009), solder, 0.92, 0.18, 0.0);
            tmp.append_box(Vec3::new(off, 0.00009, s * (half + 0.00048)), Vec3::new(0.00015, 0.00009, 0.00024), solder, 0.92, 0.18, 0.0);
        }
    }
    let mat = Mat4::from_rotation_translation(Quat::from_rotation_y(rot_deg.to_radians()), center);
    m.append_transformed(&tmp, mat, None);
}

fn append_dual_male_headers(m: &mut CpuMesh, pcb_top: f32, header_x: f32, count: usize) {
    let gold = [0.90, 0.74, 0.24, 1.0];
    let half = (count as i32) / 2;
    for &hx in &[-header_x, header_x] {
        for i in 0..count {
            let z = ((i as i32) - half) as f32 * 0.00254;
            append_cylinder_y(m, Vec3::new(hx, pcb_top + 0.00004, z), 0.00095, 0.00008, 12, gold, 0.92, 0.20);
            m.append_box(Vec3::new(hx, pcb_top + 0.00125, z), Vec3::new(0.00118, 0.00125, 0.00118), [0.06, 0.06, 0.07, 1.0], 0.05, 0.78, 0.0);
            // Header pin runs from below the perfboard (y = -2.2mm) up to the top mating post
            m.append_box(Vec3::new(hx, 0.0022, z), Vec3::new(0.00032, 0.0044, 0.00032), gold, 0.94, 0.18, 0.0);
        }
    }
}

fn append_micro_usb(m: &mut CpuMesh, center: Vec3) {
    let gold = [0.90, 0.74, 0.24, 1.0];
    m.append_box(center, Vec3::new(0.0039, 0.0014, 0.0028), [0.80, 0.82, 0.86, 1.0], 0.92, 0.18, 0.0);
    // Front rolled metal shield lip + recessed dark cavity + inner tongue + 5 gold USB contacts
    m.append_box(center + Vec3::new(0.0, 0.0, 0.00285), Vec3::new(0.0041, 0.00155, 0.00012), [0.85, 0.87, 0.90, 1.0], 0.94, 0.16, 0.0);
    m.append_box(center + Vec3::new(0.0, -0.00005, 0.00272), Vec3::new(0.0034, 0.00105, 0.00028), [0.025, 0.025, 0.035, 1.0], 0.0, 0.9, 0.0);
    m.append_box(center + Vec3::new(0.0, 0.00015, 0.00235), Vec3::new(0.0024, 0.00020, 0.00075), [0.16, 0.16, 0.18, 1.0], 0.15, 0.5, 0.0);
    for p in -2..=2 {
        let px = (p as f32) * 0.00065;
        m.append_box(center + Vec3::new(px, 0.00002, 0.00245), Vec3::new(0.00016, 0.00008, 0.00065), gold, 0.94, 0.18, 0.0);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 5 HIGH-DETAIL PROCEDURAL MICROCONTROLLER BOARDS
// ─────────────────────────────────────────────────────────────────────────────

fn build_esp32_devkit() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let solder = [0.84, 0.86, 0.89, 1.0];
    let gold = [0.88, 0.72, 0.24, 1.0];

    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0140, 0.0008, 0.0258), [0.075, 0.082, 0.092, 1.0], 0.08, 0.72, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.00003, -0.0248), Vec3::new(0.0132, 0.00003, 0.00018), [0.85, 0.86, 0.88, 1.0], 0.0, 0.8, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.00003,  0.0248), Vec3::new(0.0132, 0.00003, 0.00018), [0.85, 0.86, 0.88, 1.0], 0.0, 0.8, 0.0);
    for &(mx, mz) in &[(-0.0114, -0.0230), (0.0114, -0.0230), (-0.0114, 0.0230), (0.0114, 0.0230)] {
        append_mounting_hole(&mut m, mx, pcb_top, mz, 0.00165, 0.00105);
    }

    // ESP-WROOM-32 module + RF can + castellated pads + Wi-Fi antenna
    m.append_box(Vec3::new(0.0, pcb_top + 0.0004, -0.0130), Vec3::new(0.0090, 0.0004, 0.0127), [0.055, 0.060, 0.068, 1.0], 0.1, 0.65, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.0019, -0.0096), Vec3::new(0.0080, 0.00125, 0.0088), [0.78, 0.80, 0.83, 1.0], 0.88, 0.24, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.0032, -0.0096), Vec3::new(0.0076, 0.00012, 0.0084), [0.83, 0.85, 0.88, 1.0], 0.90, 0.20, 0.0);
    for i in 0..14 {
        let z = -0.0175 + (i as f32) * 0.00127;
        m.append_box(Vec3::new(-0.0091, pcb_top + 0.00032, z), Vec3::new(0.00045, 0.00032, 0.00032), solder, 0.92, 0.20, 0.0);
        m.append_box(Vec3::new( 0.0091, pcb_top + 0.00032, z), Vec3::new(0.00045, 0.00032, 0.00032), solder, 0.92, 0.20, 0.0);
    }
    for i in 0..10 {
        let x = -0.0057 + (i as f32) * 0.00127;
        m.append_box(Vec3::new(x, pcb_top + 0.00032, -0.0003), Vec3::new(0.00032, 0.00032, 0.00045), solder, 0.92, 0.20, 0.0);
    }
    m.append_box(Vec3::new(-0.0062, pcb_top + 0.00084, -0.0218), Vec3::new(0.00035, 0.00005, 0.0026), gold, 0.92, 0.18, 0.0);
    m.append_box(Vec3::new(-0.0034, pcb_top + 0.00084, -0.0242), Vec3::new(0.0031, 0.00005, 0.00035), gold, 0.92, 0.18, 0.0);
    m.append_box(Vec3::new(-0.0006, pcb_top + 0.00084, -0.0222), Vec3::new(0.00035, 0.00005, 0.0021), gold, 0.92, 0.18, 0.0);
    m.append_box(Vec3::new( 0.0024, pcb_top + 0.00084, -0.0204), Vec3::new(0.0031, 0.00005, 0.00035), gold, 0.92, 0.18, 0.0);
    m.append_box(Vec3::new( 0.0054, pcb_top + 0.00084, -0.0224), Vec3::new(0.00035, 0.00005, 0.0021), gold, 0.92, 0.18, 0.0);
    m.append_box(Vec3::new( 0.0068, pcb_top + 0.00084, -0.0242), Vec3::new(0.0017, 0.00005, 0.00035), gold, 0.92, 0.18, 0.0);

    // CP2102 QFN-28 + AMS1117 SOT-223 + passives + Micro-USB + EN/BOOT
    append_qfn_ic(&mut m, Vec3::new(0.0, pcb_top, 0.0075), 0.0025, 0.0009, 7, 0.0);
    m.append_box(Vec3::new(-0.0056, pcb_top + 0.00075, 0.0142), Vec3::new(0.0018, 0.00075, 0.0032), [0.08, 0.08, 0.09, 1.0], 0.12, 0.45, 0.0);
    m.append_box(Vec3::new(-0.0077, pcb_top + 0.00032, 0.0142), Vec3::new(0.00055, 0.00032, 0.0016), solder, 0.92, 0.20, 0.0);
    for dz in [-0.0022, 0.0, 0.0022] {
        m.append_box(Vec3::new(-0.0034, pcb_top + 0.00025, 0.0142 + dz), Vec3::new(0.00055, 0.00025, 0.00036), solder, 0.92, 0.20, 0.0);
    }
    append_smd_0603(&mut m, Vec3::new(-0.0068, pcb_top + 0.00028, 0.0055), false, true);
    append_smd_0603(&mut m, Vec3::new(-0.0068, pcb_top + 0.00028, 0.0082), false, true);
    append_smd_0603(&mut m, Vec3::new( 0.0068, pcb_top + 0.00028, 0.0055), false, false);
    append_smd_0603(&mut m, Vec3::new( 0.0068, pcb_top + 0.00028, 0.0082), false, false);
    append_micro_usb(&mut m, Vec3::new(0.0, pcb_top + 0.0014, 0.0238));
    append_smd_tactile(&mut m, Vec3::new(-0.0072, pcb_top + 0.00055, 0.0212), [0.14, 0.14, 0.16, 1.0]);
    append_smd_tactile(&mut m, Vec3::new( 0.0072, pcb_top + 0.00055, 0.0212), [0.14, 0.14, 0.16, 1.0]);
    append_dual_male_headers(&mut m, pcb_top, 0.0127, 15);
    m
}

fn build_arduino_uno() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let solder = [0.84, 0.86, 0.89, 1.0];
    let gold = [0.88, 0.72, 0.24, 1.0];

    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0266, 0.0008, 0.0343), [0.015, 0.39, 0.44, 1.0], 0.08, 0.56, 0.0);
    for &(mx, mz) in &[(-0.0235, -0.0195), (0.0235, -0.0195), (-0.0185, 0.0305), (0.0195, 0.0305)] {
        append_mounting_hole(&mut m, mx, pcb_top, mz, 0.0022, 0.00155);
    }

    // ATmega328P DIP-28 in socket + 28 leads
    let (mx, mz) = (0.0075, 0.0085);
    m.append_box(Vec3::new(mx, pcb_top + 0.0014, mz), Vec3::new(0.0044, 0.0014, 0.0182), [0.08, 0.08, 0.09, 1.0], 0.05, 0.72, 0.0);
    m.append_box(Vec3::new(mx, pcb_top + 0.0034, mz), Vec3::new(0.0037, 0.0013, 0.0176), [0.06, 0.06, 0.07, 1.0], 0.10, 0.48, 0.0);
    append_cylinder_y(&mut m, Vec3::new(mx, pcb_top + 0.00472, mz - 0.0172), 0.0011, 0.00008, 12, [0.16, 0.16, 0.18, 1.0], 0.05, 0.6);
    for i in 0..14 {
        let pz = mz - 0.0165 + (i as f32) * 0.00254;
        m.append_box(Vec3::new(mx - 0.0041, pcb_top + 0.0022, pz), Vec3::new(0.00045, 0.0016, 0.00032), solder, 0.90, 0.22, 0.0);
        m.append_box(Vec3::new(mx + 0.0041, pcb_top + 0.0022, pz), Vec3::new(0.00045, 0.0016, 0.00032), solder, 0.90, 0.22, 0.0);
    }

    // ATmega16U2 QFP-32 + 16MHz crystal
    append_qfn_ic(&mut m, Vec3::new(-0.0075, pcb_top, -0.0145), 0.0028, 0.0010, 8, 45.0);
    m.append_box(Vec3::new(-0.0045, pcb_top + 0.0015, -0.0035), Vec3::new(0.0022, 0.0015, 0.0048), [0.84, 0.86, 0.89, 1.0], 0.92, 0.18, 0.0);

    // Full-size USB-B port & Cylindrical DC Barrel Jack
    m.append_box(Vec3::new(-0.0155, pcb_top + 0.0054, -0.0265), Vec3::new(0.0060, 0.0054, 0.0080), [0.82, 0.84, 0.87, 1.0], 0.92, 0.20, 0.0);
    m.append_box(Vec3::new(-0.0155, pcb_top + 0.0054, -0.0344), Vec3::new(0.0046, 0.0040, 0.00025), [0.04, 0.04, 0.05, 1.0], 0.0, 0.9, 0.0);
    m.append_box(Vec3::new(-0.0155, pcb_top + 0.0054, -0.0333), Vec3::new(0.0022, 0.0015, 0.0014), [0.92, 0.92, 0.94, 1.0], 0.05, 0.45, 0.0);

    m.append_box(Vec3::new(0.0165, pcb_top + 0.0052, -0.0272), Vec3::new(0.0045, 0.0052, 0.0070), [0.07, 0.07, 0.08, 1.0], 0.05, 0.62, 0.0);
    append_cylinder_z(&mut m, Vec3::new(0.0165, pcb_top + 0.0052, -0.0342), 0.0032, 0.0003, 18, [0.02, 0.02, 0.03, 1.0], 0.0, 0.9);
    append_cylinder_z(&mut m, Vec3::new(0.0165, pcb_top + 0.0052, -0.0332), 0.00095, 0.0024, 14, solder, 0.92, 0.2);

    // Dual 47uF aluminum electrolytic capacitors
    for &cz in &[-0.0155_f32, -0.0082_f32] {
        append_cylinder_y(&mut m, Vec3::new(0.0075, pcb_top + 0.0034, cz), 0.0030, 0.0064, 22, [0.82, 0.84, 0.88, 1.0], 0.90, 0.20);
        m.append_box(Vec3::new(0.0075, pcb_top + 0.00035, cz), Vec3::new(0.0032, 0.00035, 0.0032), [0.07, 0.07, 0.08, 1.0], 0.05, 0.7, 0.0);
    }

    // ICSP 2x3 + Reset button
    for ix in 0..3 {
        for iz in 0..2 {
            let px = -0.00254 + (ix as f32) * 0.00254;
            let pz = 0.0285 + (iz as f32) * 0.00254;
            m.append_box(Vec3::new(px, pcb_top + 0.0012, pz), Vec3::new(0.0011, 0.0012, 0.0011), [0.06, 0.06, 0.07, 1.0], 0.05, 0.8, 0.0);
            m.append_box(Vec3::new(px, pcb_top + 0.0028, pz), Vec3::new(0.00032, 0.0020, 0.00032), gold, 0.94, 0.18, 0.0);
        }
    }
    append_smd_tactile(&mut m, Vec3::new(-0.0215, pcb_top + 0.00055, -0.0285), [0.92, 0.92, 0.94, 1.0]);

    // 4 Female header strips aligned exactly to registry.rs anchors (x = +-0.02413, y_top = 0.0102)
    m.append_box(Vec3::new(-0.02413, pcb_top + 0.0042, 0.00254), Vec3::new(0.0013, 0.0042, 0.0070), [0.07, 0.07, 0.08, 1.0], 0.05, 0.75, 0.0);
    m.append_box(Vec3::new(-0.02413, pcb_top + 0.0042, 0.01905), Vec3::new(0.0013, 0.0042, 0.0080), [0.07, 0.07, 0.08, 1.0], 0.05, 0.75, 0.0);
    m.append_box(Vec3::new( 0.02413, pcb_top + 0.0042, -0.00127), Vec3::new(0.0013, 0.0042, 0.0082), [0.07, 0.07, 0.08, 1.0], 0.05, 0.75, 0.0);
    m.append_box(Vec3::new( 0.02413, pcb_top + 0.0042,  0.01905), Vec3::new(0.0013, 0.0042, 0.0108), [0.07, 0.07, 0.08, 1.0], 0.05, 0.75, 0.0);
    m
}

fn build_arduino_nano() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let gold = [0.90, 0.74, 0.24, 1.0];
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0092, 0.0008, 0.0225), [0.05, 0.26, 0.56, 1.0], 0.08, 0.58, 0.0);
    // Rotated 45 deg ATmega328P TQFP-32
    append_qfn_ic(&mut m, Vec3::new(0.0, pcb_top, -0.0015), 0.0035, 0.0010, 8, 45.0);
    // Mini-USB silver port at +Z
    m.append_box(Vec3::new(0.0, pcb_top + 0.0019, 0.0202), Vec3::new(0.0038, 0.0019, 0.0044), [0.80, 0.82, 0.86, 1.0], 0.92, 0.20, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.0019, 0.0245), Vec3::new(0.0031, 0.0012, 0.0002), [0.03, 0.03, 0.04, 1.0], 0.0, 0.9, 0.0);
    // Reset switch & ICSP 2x3 at -Z
    append_smd_tactile(&mut m, Vec3::new(0.0, pcb_top + 0.00055, 0.0095), [0.92, 0.92, 0.94, 1.0]);
    for ix in 0..3 {
        for iz in 0..2 {
            let px = -0.00254 + ix as f32 * 0.00254;
            let pz = -0.0185 + iz as f32 * 0.00254;
            m.append_box(Vec3::new(px, pcb_top + 0.0022, pz), Vec3::new(0.0003, 0.0018, 0.0003), gold, 0.92, 0.2, 0.0);
        }
    }
    append_dual_male_headers(&mut m, pcb_top, 0.00762, 15);
    m
}

fn build_rp2040_pico() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    // Iconic Raspberry Pi green FR4 PCB (21mm x 51mm)
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0105, 0.0008, 0.0255), [0.06, 0.42, 0.18, 1.0], 0.08, 0.60, 0.0);
    for &(mx, mz) in &[(-0.0057, -0.0232), (0.0057, -0.0232), (-0.0057, 0.0232), (0.0057, 0.0232)] {
        append_mounting_hole(&mut m, mx, pcb_top, mz, 0.0014, 0.00095);
    }
    // Centered RP2040 QFN-56 + QSPI Flash + 12MHz crystal + white BOOTSEL button
    append_qfn_ic(&mut m, Vec3::new(0.0, pcb_top, 0.0015), 0.0035, 0.0009, 14, 0.0);
    append_qfn_ic(&mut m, Vec3::new(0.0, pcb_top, -0.0085), 0.0018, 0.0008, 4, 0.0);
    append_smd_tactile(&mut m, Vec3::new(0.0015, pcb_top + 0.00055, 0.0125), [0.95, 0.95, 0.96, 1.0]);
    append_smd_0603(&mut m, Vec3::new(-0.0045, pcb_top + 0.00028, 0.0080), true, true);
    append_smd_0603(&mut m, Vec3::new(-0.0045, pcb_top + 0.00028, 0.0110), true, false);
    append_micro_usb(&mut m, Vec3::new(0.0, pcb_top + 0.0014, 0.0235));
    append_dual_male_headers(&mut m, pcb_top, 0.00889, 15);
    m
}

fn build_stm32_bluepill() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0114, 0.0008, 0.0265), [0.04, 0.22, 0.58, 1.0], 0.08, 0.58, 0.0);
    // 45 deg rotated STM32F103C8 LQFP-48
    append_qfn_ic(&mut m, Vec3::new(0.0, pcb_top, -0.0020), 0.0036, 0.0011, 12, 45.0);
    // 8MHz metallic crystal + yellow BOOT0/BOOT1 jumper headers
    m.append_box(Vec3::new(0.0, pcb_top + 0.0012, -0.0120), Vec3::new(0.0025, 0.0012, 0.0016), [0.84, 0.86, 0.89, 1.0], 0.92, 0.20, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.0022, 0.0095), Vec3::new(0.0038, 0.0022, 0.0013), [0.94, 0.78, 0.14, 1.0], 0.05, 0.5, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.0022, 0.0128), Vec3::new(0.0038, 0.0022, 0.0013), [0.94, 0.78, 0.14, 1.0], 0.05, 0.5, 0.0);
    append_smd_tactile(&mut m, Vec3::new(0.0, pcb_top + 0.00055, -0.0175), [0.92, 0.92, 0.94, 1.0]);
    append_micro_usb(&mut m, Vec3::new(0.0, pcb_top + 0.0014, 0.0245));
    append_dual_male_headers(&mut m, pcb_top, 0.00762, 15);
    m
}

fn build_waveshare_rp2040_zero() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let gold = [0.90, 0.74, 0.24, 1.0];
    let blue_pcb = [0.06, 0.28, 0.65, 1.0];

    // Waveshare blue PCB sized so pins at +-7.62mm and z=+10.16mm sit right at the outer edge
    m.append_box(
        Vec3::new(0.0, 0.0008, 0.0),
        Vec3::new(0.0082, 0.0008, 0.0115),
        blue_pcb,
        0.08,
        0.58,
        0.0,
    );

    // USB Type-C connector at top (-Z)
    // Receptacle metal body: 8.9mm wide, ~3.1mm high, ~7.3mm deep
    let usb_center = Vec3::new(0.0, pcb_top + 0.0016, -0.0105);
    m.append_box(
        usb_center,
        Vec3::new(0.0044, 0.00155, 0.0036),
        [0.82, 0.84, 0.88, 1.0],
        0.92,
        0.18,
        0.0,
    );
    // Dark USB-C opening facing -Z
    m.append_box(
        usb_center + Vec3::new(0.0, 0.0, -0.00365),
        Vec3::new(0.0038, 0.0011, 0.0002),
        [0.02, 0.02, 0.03, 1.0],
        0.0,
        0.9,
        0.0,
    );
    // Center plastic tongue
    m.append_box(
        usb_center + Vec3::new(0.0, 0.0, -0.0028),
        Vec3::new(0.0032, 0.0003, 0.0010),
        [0.12, 0.12, 0.14, 1.0],
        0.1,
        0.6,
        0.0,
    );

    // Centered RP2040 QFN-56 chip (7x7mm)
    append_qfn_ic(&mut m, Vec3::new(0.0, pcb_top, 0.0032), 0.0035, 0.0009, 14, 0.0);

    // QSPI Flash IC (W25Q16JV SOIC-8 or similar small package)
    append_qfn_ic(&mut m, Vec3::new(0.0, pcb_top, -0.0035), 0.0020, 0.0008, 4, 0.0);

    // BOOT & RESET SMD tactile push buttons
    // BOOT button on the left, RESET button on the right
    append_smd_tactile(&mut m, Vec3::new(-0.0045, pcb_top + 0.00055, 0.0078), [0.94, 0.94, 0.96, 1.0]);
    append_smd_tactile(&mut m, Vec3::new(0.0045, pcb_top + 0.00055, 0.0078), [0.94, 0.94, 0.96, 1.0]);

    // Onboard WS2812 RGB LED (5050 or 2020 package) on GP16
    m.append_box(
        Vec3::new(0.0, pcb_top + 0.00045, 0.0085),
        Vec3::new(0.0010, 0.00045, 0.0010),
        [0.92, 0.92, 0.92, 1.0],
        0.1,
        0.4,
        0.0,
    );
    // White/diffuse emitter window
    m.append_box(
        Vec3::new(0.0, pcb_top + 0.00092, 0.0085),
        Vec3::new(0.0007, 0.00005, 0.0007),
        [0.85, 0.88, 0.95, 1.0],
        0.0,
        0.2,
        0.0,
    );

    // Left header pins (9 pins from z = -0.01016 to z = 0.01016)
    let header_x = 0.00762;
    for i in 0..9 {
        let z = -0.01016 + (i as f32) * 0.00254;
        append_cylinder_y(&mut m, Vec3::new(-header_x, pcb_top + 0.00004, z), 0.00095, 0.00008, 12, gold, 0.92, 0.20);
        m.append_box(Vec3::new(-header_x, pcb_top + 0.00125, z), Vec3::new(0.00118, 0.00125, 0.00118), [0.06, 0.06, 0.07, 1.0], 0.05, 0.78, 0.0);
        m.append_box(Vec3::new(-header_x, 0.0022, z), Vec3::new(0.00032, 0.0044, 0.00032), gold, 0.94, 0.18, 0.0);
    }

    // Right header pins (9 pins: GP0..GP8 from z = -0.01016 to z = 0.01016)
    for i in 0..9 {
        let z = -0.01016 + (i as f32) * 0.00254;
        append_cylinder_y(&mut m, Vec3::new(header_x, pcb_top + 0.00004, z), 0.00095, 0.00008, 12, gold, 0.92, 0.20);
        m.append_box(Vec3::new(header_x, pcb_top + 0.00125, z), Vec3::new(0.00118, 0.00125, 0.00118), [0.06, 0.06, 0.07, 1.0], 0.05, 0.78, 0.0);
        m.append_box(Vec3::new(header_x, 0.0022, z), Vec3::new(0.00032, 0.0044, 0.00032), gold, 0.94, 0.18, 0.0);
    }

    // Bottom edge pins (GP13, GP12, GP11, GP10, GP9 at z = 0.01016)
    for &bx in &[-0.00508, -0.00254, 0.0, 0.00254, 0.00508] {
        let z = 0.01016;
        append_cylinder_y(&mut m, Vec3::new(bx, pcb_top + 0.00004, z), 0.00095, 0.00008, 12, gold, 0.92, 0.20);
        m.append_box(Vec3::new(bx, pcb_top + 0.00125, z), Vec3::new(0.00118, 0.00125, 0.00118), [0.06, 0.06, 0.07, 1.0], 0.05, 0.78, 0.0);
        m.append_box(Vec3::new(bx, 0.0022, z), Vec3::new(0.00032, 0.0044, 0.00032), gold, 0.94, 0.18, 0.0);
    }

    // RP2040 QFN-56 chip on the underside (y = -0.00045)
    m.append_box(
        Vec3::new(0.0, -0.00045, 0.0015),
        Vec3::new(0.0035, 0.00045, 0.0035),
        [0.08, 0.08, 0.09, 1.0],
        0.1,
        0.5,
        0.0,
    );

    // Underside / bottom SMD pads (GND, GP25..GP17 as shown in user pinout)
    for idx in 0..10 {
        let pz = -0.0065 + (idx as f32) * 0.0014;
        m.append_box(
            Vec3::new(0.0035, -0.00005, pz),
            Vec3::new(0.0008, 0.00005, 0.00045),
            gold,
            0.92,
            0.20,
            0.0,
        );
    }

    m
}

// ─────────────────────────────────────────────────────────────────────────────
// 14 HIGH-DETAIL INTERACTIVE PROCEDURAL COMPONENTS (2.54mm HOLE-ALIGNED)
// ─────────────────────────────────────────────────────────────────────────────

fn build_led(dome_color: [f32; 4]) -> CpuMesh {
    let mut m = CpuMesh::default();
    let lead = [0.84, 0.86, 0.90, 1.0];
    // Square 0.5mm tinned through-hole leads poking through the 1.6mm perfboard down to y = -2.4mm
    m.append_box(Vec3::new(0.0, 0.0014, 0.0), Vec3::new(0.00024, 0.0038, 0.00024), lead, 0.92, 0.18, 0.0);
    m.append_box(Vec3::new(0.00254, 0.0014, 0.0), Vec3::new(0.00024, 0.0038, 0.00024), lead, 0.92, 0.18, 0.0);
    let cx = 0.00127;
    append_cylinder_y(&mut m, Vec3::new(cx, 0.0052, 0.0), 0.00285, 0.0009, 28, dome_color, 0.05, 0.18);
    append_cylinder_y(&mut m, Vec3::new(cx, 0.0080, 0.0), 0.00248, 0.0048, 28, dome_color, 0.05, 0.14);
    append_hemisphere_y(&mut m, Vec3::new(cx, 0.0104, 0.0), 0.00248, 12, 28, dome_color, 0.05, 0.12);
    m
}

fn build_rgb_led() -> CpuMesh {
    let mut m = CpuMesh::default();
    let lead = [0.84, 0.86, 0.90, 1.0];
    for x in [-0.00254, 0.0, 0.00254, 0.00508] {
        m.append_box(Vec3::new(x, 0.0014, 0.0), Vec3::new(0.00024, 0.0038, 0.00024), lead, 0.92, 0.18, 0.0);
    }
    let cx = 0.00127;
    let frosted = [0.90, 0.93, 0.97, 1.0];
    append_cylinder_y(&mut m, Vec3::new(cx, 0.0052, 0.0), 0.0031, 0.0009, 24, frosted, 0.05, 0.25);
    append_cylinder_y(&mut m, Vec3::new(cx, 0.0080, 0.0), 0.00275, 0.0048, 24, frosted, 0.05, 0.22);
    append_hemisphere_y(&mut m, Vec3::new(cx, 0.0104, 0.0), 0.00275, 10, 24, frosted, 0.05, 0.20);
    m
}

fn build_button(pressed: bool) -> CpuMesh {
    let mut m = CpuMesh::default();
    let metal = [0.80, 0.82, 0.86, 1.0];
    let cx = 0.00254;
    m.append_box(Vec3::new(cx, 0.0022, 0.0), Vec3::new(0.0032, 0.0018, 0.0032), [0.10, 0.10, 0.12, 1.0], 0.08, 0.65, 0.0);
    m.append_box(Vec3::new(cx, 0.0041, 0.0), Vec3::new(0.0030, 0.00022, 0.0030), metal, 0.88, 0.22, 0.0);
    for sx in [-0.0022, 0.0022] {
        for sz in [-0.0022, 0.0022] {
            append_cylinder_y(&mut m, Vec3::new(cx + sx, 0.0043, sz), 0.00042, 0.00024, 12, [0.08, 0.08, 0.10, 1.0], 0.05, 0.6);
        }
    }
    let plunger_y = if pressed { 0.0047 } else { 0.0055 };
    let cap_col = if pressed { [0.22, 0.84, 0.42, 1.0] } else { [0.86, 0.20, 0.18, 1.0] };
    append_cylinder_y(&mut m, Vec3::new(cx, plunger_y, 0.0), 0.00175, 0.0022, 20, cap_col, 0.08, 0.35);
    m.append_box(Vec3::new(0.0, -0.0002, 0.0), Vec3::new(0.00032, 0.0022, 0.00032), metal, 0.92, 0.2, 0.0);
    m.append_box(Vec3::new(0.00508, -0.0002, 0.0), Vec3::new(0.00032, 0.0022, 0.00032), metal, 0.92, 0.2, 0.0);
    m
}

fn build_resistor() -> CpuMesh {
    let mut m = CpuMesh::default();
    let lead = [0.84, 0.86, 0.90, 1.0];
    let ceramic = [0.85, 0.74, 0.54, 1.0];
    append_cylinder_x(&mut m, Vec3::new(0.0, 0.0026, 0.0), 0.00028, 0.0102, 12, lead, 0.92, 0.18);
    append_cylinder_y(&mut m, Vec3::new(-0.00508, 0.0001, 0.0), 0.00028, 0.0050, 12, lead, 0.92, 0.18);
    append_cylinder_y(&mut m, Vec3::new( 0.00508, 0.0001, 0.0), 0.00028, 0.0050, 12, lead, 0.92, 0.18);
    append_cylinder_x(&mut m, Vec3::new(0.0, 0.0026, 0.0), 0.00105, 0.0046, 20, ceramic, 0.05, 0.55);
    append_cylinder_x(&mut m, Vec3::new(-0.0024, 0.0026, 0.0), 0.00122, 0.0014, 20, ceramic, 0.05, 0.55);
    append_cylinder_x(&mut m, Vec3::new( 0.0024, 0.0026, 0.0), 0.00122, 0.0014, 20, ceramic, 0.05, 0.55);
    append_cylinder_x(&mut m, Vec3::new(-0.0016, 0.0026, 0.0), 0.00109, 0.00048, 20, [0.86, 0.12, 0.12, 1.0], 0.08, 0.38);
    append_cylinder_x(&mut m, Vec3::new(-0.0006, 0.0026, 0.0), 0.00109, 0.00048, 20, [0.86, 0.12, 0.12, 1.0], 0.08, 0.38);
    append_cylinder_x(&mut m, Vec3::new( 0.0004, 0.0026, 0.0), 0.00109, 0.00048, 20, [0.42, 0.22, 0.08, 1.0], 0.08, 0.38);
    append_cylinder_x(&mut m, Vec3::new( 0.0017, 0.0026, 0.0), 0.00109, 0.00048, 20, [0.88, 0.72, 0.20, 1.0], 0.88, 0.22);
    m
}

fn build_oled() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let gold = [0.88, 0.72, 0.24, 1.0];
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0135, 0.0008, 0.0135), [0.06, 0.22, 0.56, 1.0], 0.08, 0.58, 0.0);
    for &(mx, mz) in &[(-0.010, -0.0112), (0.0125, -0.0112), (-0.010, 0.0112), (0.0125, 0.0112)] {
        append_mounting_hole(&mut m, mx, pcb_top, mz, 0.0015, 0.00095);
    }
    m.append_box(Vec3::new(0.00127, pcb_top + 0.00065, 0.0015), Vec3::new(0.0124, 0.00065, 0.0086), [0.03, 0.04, 0.06, 1.0], 0.25, 0.12, 0.0);
    m.append_box(Vec3::new(0.00127, pcb_top + 0.00132, 0.0012), Vec3::new(0.0108, 0.00004, 0.0056), [0.015, 0.025, 0.045, 1.0], 0.15, 0.08, 0.0);
    m.append_box(Vec3::new(0.00127, pcb_top + 0.00035, 0.0106), Vec3::new(0.0052, 0.00025, 0.0012), [0.76, 0.44, 0.14, 1.0], 0.4, 0.4, 0.0);
    for x in [-0.00254, 0.0, 0.00254, 0.00508] {
        append_cylinder_y(&mut m, Vec3::new(x, pcb_top + 0.00004, -0.01016), 0.00092, 0.00008, 12, gold, 0.9, 0.22);
        m.append_box(Vec3::new(x, pcb_top + 0.0012, -0.01016), Vec3::new(0.0011, 0.0012, 0.0011), [0.06, 0.06, 0.07, 1.0], 0.05, 0.8, 0.0);
        m.append_box(Vec3::new(x, pcb_top + 0.0028, -0.01016), Vec3::new(0.00032, 0.0020, 0.00032), gold, 0.94, 0.18, 0.0);
    }
    m
}

fn build_servo() -> CpuMesh {
    let mut m = CpuMesh::default();
    let blue = [0.10, 0.40, 0.84, 1.0];
    let white = [0.94, 0.94, 0.96, 1.0];
    let gold = [0.88, 0.72, 0.24, 1.0];
    m.append_box(Vec3::new(0.0, 0.0082, 0.0), Vec3::new(0.0112, 0.0082, 0.0061), blue, 0.08, 0.30, 0.0);
    m.append_box(Vec3::new(0.0, 0.0115, 0.0), Vec3::new(0.0160, 0.0011, 0.0061), blue, 0.08, 0.30, 0.0);
    append_cylinder_y(&mut m, Vec3::new(-0.0052, 0.0178, 0.0), 0.0058, 0.0032, 24, blue, 0.08, 0.28);
    append_cylinder_y(&mut m, Vec3::new( 0.0010, 0.0173, 0.0), 0.0028, 0.0022, 18, blue, 0.08, 0.28);
    append_cylinder_y(&mut m, Vec3::new(-0.0052, 0.0202, 0.0), 0.0022, 0.0022, 18, white, 0.05, 0.35);
    for x in [-0.00254, 0.0, 0.00254] {
        m.append_box(Vec3::new(x, 0.0018, 0.00762), Vec3::new(0.00035, 0.0018, 0.00035), gold, 0.92, 0.2, 0.0);
    }
    m
}

fn build_potentiometer() -> CpuMesh {
    let mut m = CpuMesh::default();
    let metal = [0.82, 0.84, 0.88, 1.0];
    m.append_box(Vec3::new(0.0, 0.0046, 0.0), Vec3::new(0.0048, 0.0046, 0.0048), [0.12, 0.36, 0.78, 1.0], 0.08, 0.45, 0.0);
    // Hex nut + threaded metal bushing (rotatable knob is drawn separately using `inst.value`)
    append_cylinder_y(&mut m, Vec3::new(0.0, 0.0097, 0.0), 0.0042, 0.0010, 6, metal, 0.90, 0.24);
    append_cylinder_y(&mut m, Vec3::new(0.0, 0.0114, 0.0), 0.0032, 0.0028, 24, metal, 0.88, 0.22);
    for x in [-0.00254, 0.0, 0.00254] {
        m.append_box(Vec3::new(x, -0.0002, 0.00508), Vec3::new(0.00032, 0.0025, 0.00032), metal, 0.92, 0.2, 0.0);
    }
    m
}

/// Rotatable knurled rotary knob for `potentiometer-10k` pivoted at `(0, 0, 0)`.
/// Indicator bar starts along `-Z` so rotating by `(0.5 - value) * 270°` sweeps clockwise
/// from 7:30 (`0%`) through 12:00 (`50%`) to 4:30 (`100%`).
pub fn build_potentiometer_knob() -> CpuMesh {
    let mut m = CpuMesh::default();
    append_cylinder_y(&mut m, Vec3::new(0.0, 0.0040, 0.0), 0.0027, 0.0080, 24, [0.12, 0.12, 0.14, 1.0], 0.1, 0.48);
    for k in 0..18 {
        let a = (k as f32 / 18.0) * TAU;
        m.append_box(
            Vec3::new(a.cos() * 0.00272, 0.0040, a.sin() * 0.00272),
            Vec3::new(0.00018, 0.0038, 0.00018),
            [0.20, 0.21, 0.24, 1.0],
            0.15,
            0.5,
            0.0,
        );
    }
    // High-contrast white pointer bar on top of the knob (extends along -Z from center)
    m.append_box(Vec3::new(0.0, 0.0081, -0.0014), Vec3::new(0.00038, 0.00018, 0.0011), [0.98, 0.98, 0.98, 1.0], 0.0, 0.45, 0.15);
    m
}

fn build_buzzer() -> CpuMesh {
    let mut m = CpuMesh::default();
    let metal = [0.84, 0.86, 0.90, 1.0];
    let cx = 0.00254;
    append_cylinder_y(&mut m, Vec3::new(cx, 0.0048, 0.0), 0.0060, 0.0092, 28, [0.07, 0.07, 0.08, 1.0], 0.08, 0.42);
    append_cylinder_y(&mut m, Vec3::new(cx, 0.00945, 0.0), 0.0018, 0.0002, 18, [0.76, 0.64, 0.22, 1.0], 0.88, 0.25);
    m.append_box(Vec3::new(0.0, -0.0003, 0.0), Vec3::new(0.00032, 0.0022, 0.00032), metal, 0.92, 0.2, 0.0);
    m.append_box(Vec3::new(0.00508, -0.0003, 0.0), Vec3::new(0.00032, 0.0022, 0.00032), metal, 0.92, 0.2, 0.0);
    m
}

fn build_dht22() -> CpuMesh {
    let mut m = CpuMesh::default();
    let white = [0.92, 0.93, 0.95, 1.0];
    let metal = [0.84, 0.86, 0.90, 1.0];
    m.append_box(Vec3::new(0.0, 0.0085, 0.0), Vec3::new(0.0075, 0.0075, 0.0038), white, 0.05, 0.42, 0.0);
    for row in 0..4 {
        let y = 0.0055 + row as f32 * 0.0022;
        m.append_box(Vec3::new(0.0, y, 0.00385), Vec3::new(0.0056, 0.0005, 0.00012), [0.16, 0.18, 0.20, 1.0], 0.0, 0.8, 0.0);
    }
    for x in [-0.00254, 0.0, 0.00254] {
        m.append_box(Vec3::new(x, -0.0001, 0.0), Vec3::new(0.00030, 0.0028, 0.00030), metal, 0.92, 0.2, 0.0);
    }
    m
}

fn build_hcsr04() -> CpuMesh {
    let mut m = CpuMesh::default();
    let blue = [0.06, 0.28, 0.62, 1.0];
    let metal = [0.84, 0.86, 0.90, 1.0];
    let cx = 0.00127;
    m.append_box(Vec3::new(cx, 0.0110, 0.0), Vec3::new(0.0220, 0.0100, 0.0008), blue, 0.1, 0.55, 0.0);
    // Smooth cylindrical metallic ultrasonic transducers facing +Z
    for sx in [-0.0125, 0.0125] {
        append_cylinder_z(&mut m, Vec3::new(cx + sx, 0.0110, 0.0062), 0.0078, 0.0112, 24, metal, 0.90, 0.22);
        append_cylinder_z(&mut m, Vec3::new(cx + sx, 0.0110, 0.0119), 0.0064, 0.0003, 24, [0.14, 0.15, 0.18, 1.0], 0.4, 0.5);
    }
    for x in [-0.00254, 0.0, 0.00254, 0.00508] {
        m.append_box(Vec3::new(x, -0.0001, 0.0), Vec3::new(0.00032, 0.0028, 0.00032), [0.88, 0.72, 0.24, 1.0], 0.92, 0.2, 0.0);
    }
    m
}

fn build_relay() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let gold = [0.88, 0.72, 0.24, 1.0];
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0130, 0.0008, 0.0170), [0.08, 0.18, 0.42, 1.0], 0.1, 0.6, 0.0);
    for &(mx, mz) in &[(-0.0110, -0.0150), (0.0110, -0.0150), (-0.0110, 0.0150), (0.0110, 0.0150)] {
        append_mounting_hole(&mut m, mx, pcb_top, mz, 0.0014, 0.0009);
    }
    m.append_box(Vec3::new(0.0, pcb_top + 0.0078, -0.0010), Vec3::new(0.0078, 0.0078, 0.0095), [0.08, 0.46, 0.88, 1.0], 0.08, 0.35, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.0046, -0.0135), Vec3::new(0.0078, 0.0046, 0.0034), [0.12, 0.54, 0.22, 1.0], 0.08, 0.5, 0.0);
    for sx in [-0.0050, 0.0, 0.0050] {
        append_cylinder_y(&mut m, Vec3::new(sx, pcb_top + 0.0094, -0.0135), 0.0016, 0.0004, 14, [0.82, 0.84, 0.88, 1.0], 0.9, 0.22);
        m.append_box(Vec3::new(sx, pcb_top + 0.00965, -0.0135), Vec3::new(0.0012, 0.00008, 0.00022), [0.18, 0.18, 0.20, 1.0], 0.2, 0.6, 0.0);
    }
    // Flyback diode (1N4007 black cylinder + silver cathode ring) + SOT-23 driver transistor + status SMD LEDs
    append_cylinder_x(&mut m, Vec3::new(-0.0065, pcb_top + 0.0012, 0.0102), 0.0009, 0.0036, 14, [0.08, 0.08, 0.09, 1.0], 0.1, 0.45);
    append_cylinder_x(&mut m, Vec3::new(-0.0052, pcb_top + 0.0012, 0.0102), 0.00093, 0.0006, 14, [0.85, 0.87, 0.90, 1.0], 0.9, 0.2);
    append_smd_0603(&mut m, Vec3::new(0.0065, pcb_top + 0.00028, 0.0102), false, false);
    append_smd_0603(&mut m, Vec3::new(0.0065, pcb_top + 0.00028, 0.0125), false, true);
    for x in [-0.00254, 0.0, 0.00254] {
        m.append_box(Vec3::new(x, pcb_top + 0.0016, 0.0127), Vec3::new(0.00035, 0.0022, 0.00035), gold, 0.92, 0.2, 0.0);
    }
    m
}

fn build_joystick(_pressed: bool) -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let gold = [0.90, 0.74, 0.24, 1.0];
    let metal = [0.78, 0.80, 0.84, 1.0];

    // Black KY-023 PCB (26mm x 34mm)
    m.append_box(
        Vec3::new(0.0, 0.0008, 0.0),
        Vec3::new(0.0130, 0.0008, 0.0170),
        [0.08, 0.09, 0.11, 1.0],
        0.08,
        0.62,
        0.0,
    );
    for &(mx, mz) in &[(-0.0105, -0.0145), (0.0105, -0.0145), (-0.0105, 0.0145), (0.0105, 0.0145)] {
        append_mounting_hole(&mut m, mx, pcb_top, mz, 0.0014, 0.0009);
    }

    // 2-axis potentiometer gimbal base (centered slightly toward +Z)
    let gz = 0.0020;
    m.append_box(Vec3::new(0.0, pcb_top + 0.0040, gz), Vec3::new(0.0078, 0.0040, 0.0078), metal, 0.85, 0.28, 0.0);
    // Side potentiometers (X and Y)
    m.append_box(Vec3::new(0.0086, pcb_top + 0.0032, gz), Vec3::new(0.0010, 0.0032, 0.0050), [0.12, 0.42, 0.22, 1.0], 0.1, 0.5, 0.0);
    m.append_box(Vec3::new(0.0, pcb_top + 0.0032, gz + 0.0086), Vec3::new(0.0050, 0.0032, 0.0010), [0.12, 0.42, 0.22, 1.0], 0.1, 0.5, 0.0);

    // 5-pin male header at z = -0.01270 (GND, +5V, VRx, VRy, SW)
    for i in 0..5 {
        let px = -0.00508 + (i as f32) * 0.00254;
        let pz = -0.01270;
        append_cylinder_y(&mut m, Vec3::new(px, pcb_top + 0.00004, pz), 0.00095, 0.00008, 12, gold, 0.92, 0.20);
        m.append_box(Vec3::new(px, pcb_top + 0.00125, pz), Vec3::new(0.00118, 0.00125, 0.00118), [0.06, 0.06, 0.07, 1.0], 0.05, 0.78, 0.0);
        m.append_box(Vec3::new(px, 0.0002, pz), Vec3::new(0.00032, 0.0024, 0.00032), gold, 0.94, 0.18, 0.0);
    }

    m
}

pub fn build_joystick_stick(pressed: bool) -> CpuMesh {
    let mut m = CpuMesh::default();
    let black = [0.10, 0.11, 0.13, 1.0];
    let press_y = if pressed { -0.0012 } else { 0.0 };
    // Pivot is at (0, 0, 0) = gimbal center
    append_cylinder_y(&mut m, Vec3::new(0.0, 0.0040 + press_y, 0.0), 0.0018, 0.0050, 16, black, 0.05, 0.55);
    append_cylinder_y(&mut m, Vec3::new(0.0, 0.0080 + press_y, 0.0), 0.0085, 0.0032, 24, black, 0.05, 0.45);
    append_hemisphere_y(&mut m, Vec3::new(0.0, 0.0096 + press_y, 0.0), 0.0085, 10, 24, [0.14, 0.15, 0.17, 1.0], 0.05, 0.42);
    m
}

fn append_pin_header_row(m: &mut CpuMesh, xs: &[f32], z: f32, pcb_top: f32) {
    let gold = [0.90, 0.74, 0.24, 1.0];
    let black = [0.06, 0.06, 0.07, 1.0];
    for &px in xs {
        append_cylinder_y(m, Vec3::new(px, pcb_top + 0.00004, z), 0.00095, 0.00008, 12, gold, 0.92, 0.20);
        m.append_box(Vec3::new(px, pcb_top + 0.00120, z), Vec3::new(0.00112, 0.00120, 0.00112), black, 0.05, 0.78, 0.0);
        m.append_box(Vec3::new(px, pcb_top + 0.00280, z), Vec3::new(0.00032, 0.00200, 0.00032), gold, 0.94, 0.18, 0.0);
    }
}

fn append_blue_trimmer(m: &mut CpuMesh, pos: Vec3) {
    m.append_box(pos + Vec3::Y * 0.0024, Vec3::new(0.0034, 0.0024, 0.0034), [0.12, 0.42, 0.86, 1.0], 0.05, 0.45, 0.0);
    append_cylinder_y(m, pos + Vec3::Y * 0.0049, 0.0016, 0.0004, 14, [0.88, 0.90, 0.92, 1.0], 0.88, 0.24);
    m.append_box(pos + Vec3::Y * 0.00515, Vec3::new(0.0012, 0.00008, 0.00024), [0.18, 0.20, 0.22, 1.0], 0.2, 0.6, 0.0);
}

fn build_bme_bmp_module(pcb_color: [f32; 4], is_bme: bool) -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0072, 0.0008, 0.0068), pcb_color, 0.08, 0.56, 0.0);
    append_mounting_hole(&mut m, -0.0038, pcb_top, 0.0042, 0.0012, 0.00075);
    // Metal lid LGA sensor package with pressure vent hole
    let lid_size = if is_bme { Vec3::new(0.0015, 0.00055, 0.0015) } else { Vec3::new(0.0012, 0.00050, 0.0014) };
    m.append_box(Vec3::new(0.0018, pcb_top + 0.00055, 0.0018), lid_size, [0.84, 0.86, 0.90, 1.0], 0.92, 0.22, 0.0);
    append_cylinder_y(&mut m, Vec3::new(0.0023, pcb_top + 0.00112, 0.0014), 0.00032, 0.00008, 12, [0.06, 0.06, 0.08, 1.0], 0.0, 0.9);
    append_smd_0603(&mut m, Vec3::new(-0.0018, pcb_top + 0.00028, 0.0012), false, false);
    append_smd_0603(&mut m, Vec3::new(-0.0018, pcb_top + 0.00028, 0.0030), false, true);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.00508, pcb_top);
    m
}

fn build_to92_sensor(body_color: [f32; 4]) -> CpuMesh {
    let mut m = CpuMesh::default();
    let metal = [0.84, 0.86, 0.90, 1.0];
    for x in [-0.00254, 0.0, 0.00254] {
        append_cylinder_y(&mut m, Vec3::new(x, 0.0012, 0.0), 0.00028, 0.0052, 12, metal, 0.92, 0.18);
    }
    // Flat-front TO-92 / SIP-3 sensor body
    append_cylinder_y(&mut m, Vec3::new(0.0, 0.0062, -0.0006), 0.0024, 0.0048, 20, body_color, 0.06, 0.48);
    m.append_box(Vec3::new(0.0, 0.0062, 0.0008), Vec3::new(0.0024, 0.0024, 0.0010), body_color, 0.06, 0.48, 0.0);
    m
}

fn build_pir_hcsr501() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0160, 0.0008, 0.0124), [0.10, 0.48, 0.22, 1.0], 0.08, 0.56, 0.0);
    for &(mx, mz) in &[(-0.0138, 0.0), (0.0138, 0.0)] {
        append_mounting_hole(&mut m, mx, pcb_top, mz, 0.0016, 0.0010);
    }
    // White Fresnel lens base + dome hemisphere
    m.append_box(Vec3::new(0.0, pcb_top + 0.0014, 0.0008), Vec3::new(0.0115, 0.0014, 0.0115), [0.94, 0.94, 0.96, 1.0], 0.04, 0.36, 0.0);
    append_hemisphere_y(&mut m, Vec3::new(0.0, pcb_top + 0.0028, 0.0008), 0.0108, 8, 16, [0.96, 0.96, 0.98, 1.0], 0.02, 0.32);
    // Two orange sensitivity / time trimmer pots along side
    m.append_box(Vec3::new(-0.0122, pcb_top + 0.0020, -0.0082), Vec3::new(0.0024, 0.0020, 0.0024), [0.92, 0.52, 0.14, 1.0], 0.06, 0.48, 0.0);
    m.append_box(Vec3::new(0.0122, pcb_top + 0.0020, -0.0082), Vec3::new(0.0024, 0.0020, 0.0024), [0.92, 0.52, 0.14, 1.0], 0.06, 0.48, 0.0);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254], -0.01016, pcb_top);
    m
}

fn build_mpu6050() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0105, 0.0008, 0.0088), [0.06, 0.26, 0.64, 1.0], 0.08, 0.54, 0.0);
    append_mounting_hole(&mut m, -0.0080, pcb_top, 0.0062, 0.0014, 0.00085);
    append_mounting_hole(&mut m, 0.0080, pcb_top, 0.0062, 0.0014, 0.00085);
    // QFN-24 IMU chip at center
    m.append_box(Vec3::new(0.0, pcb_top + 0.00048, 0.0012), Vec3::new(0.0022, 0.00048, 0.0022), [0.08, 0.09, 0.10, 1.0], 0.10, 0.44, 0.0);
    append_cylinder_y(&mut m, Vec3::new(-0.0014, pcb_top + 0.00099, -0.0002), 0.00028, 0.00005, 10, [0.88, 0.88, 0.90, 1.0], 0.0, 0.6);
    // Green power LED indicator
    m.append_box(Vec3::new(0.0060, pcb_top + 0.00032, 0.0005), Vec3::new(0.0007, 0.00032, 0.00045), [0.22, 0.90, 0.36, 1.0], 0.05, 0.25, 0.45);
    append_smd_0603(&mut m, Vec3::new(-0.0052, pcb_top + 0.00028, 0.0012), true, true);
    append_smd_0603(&mut m, Vec3::new(0.0040, pcb_top + 0.00028, 0.0032), false, false);
    append_pin_header_row(&mut m, &[-0.00508, -0.00254, 0.0, 0.00254, 0.00508], -0.00762, pcb_top);
    m
}

fn build_ldr_module() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0075, 0.0008, 0.0135), [0.08, 0.28, 0.66, 1.0], 0.08, 0.56, 0.0);
    // LM393 comparator SOIC-8 + blue trimmer
    m.append_box(Vec3::new(0.00127, pcb_top + 0.0008, -0.0028), Vec3::new(0.0024, 0.0008, 0.0020), [0.09, 0.09, 0.11, 1.0], 0.1, 0.45, 0.0);
    append_blue_trimmer(&mut m, Vec3::new(0.00127, pcb_top, 0.0032));
    // GL5528 photoresistor disk mounted on front edge
    append_cylinder_z(&mut m, Vec3::new(0.00127, pcb_top + 0.0028, 0.0155), 0.0032, 0.0018, 20, [0.84, 0.64, 0.36, 1.0], 0.06, 0.42);
    append_cylinder_z(&mut m, Vec3::new(0.00127, pcb_top + 0.0028, 0.0165), 0.0024, 0.0002, 20, [0.86, 0.26, 0.16, 1.0], 0.12, 0.30);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.01016, pcb_top);
    m
}

fn build_bh1750() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0092, 0.0008, 0.0072), [0.08, 0.36, 0.72, 1.0], 0.08, 0.56, 0.0);
    append_mounting_hole(&mut m, -0.0058, pcb_top, 0.0046, 0.0013, 0.0008);
    append_mounting_hole(&mut m, 0.0083, pcb_top, 0.0046, 0.0013, 0.0008);
    // Clear ambient light optical sensor chip
    m.append_box(Vec3::new(0.00127, pcb_top + 0.00055, 0.0016), Vec3::new(0.0016, 0.00055, 0.0011), [0.82, 0.90, 0.96, 1.0], 0.20, 0.15, 0.0);
    append_smd_0603(&mut m, Vec3::new(-0.0028, pcb_top + 0.00028, 0.0014), false, false);
    append_smd_0603(&mut m, Vec3::new(0.0052, pcb_top + 0.00028, 0.0014), false, true);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.00508, pcb_top);
    m
}

fn build_vl53l0x() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0095, 0.0008, 0.0072), [0.46, 0.12, 0.52, 1.0], 0.08, 0.54, 0.0);
    append_mounting_hole(&mut m, -0.0070, pcb_top, 0.0045, 0.0012, 0.00075);
    append_mounting_hole(&mut m, 0.0070, pcb_top, 0.0045, 0.0012, 0.00075);
    // Matte black optical ToF laser package with two recessed apertures
    m.append_box(Vec3::new(0.0, pcb_top + 0.00075, 0.0016), Vec3::new(0.0024, 0.00075, 0.0014), [0.08, 0.08, 0.10, 1.0], 0.12, 0.35, 0.0);
    append_cylinder_y(&mut m, Vec3::new(-0.0009, pcb_top + 0.00152, 0.0016), 0.00055, 0.00008, 14, [0.18, 0.06, 0.24, 1.0], 0.3, 0.12);
    append_cylinder_y(&mut m, Vec3::new(0.0009, pcb_top + 0.00152, 0.0016), 0.00055, 0.00008, 14, [0.12, 0.06, 0.18, 1.0], 0.3, 0.12);
    append_pin_header_row(&mut m, &[-0.00508, -0.00254, 0.0, 0.00254, 0.00508], -0.00508, pcb_top);
    m
}

fn build_mq_gas_module(cap_color: [f32; 4], radius: f32) -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0105, 0.0008, 0.0160), [0.08, 0.24, 0.56, 1.0], 0.08, 0.56, 0.0);
    // Tall stainless steel mesh gas sensing cylinder
    append_cylinder_y(&mut m, Vec3::new(0.00127, pcb_top + 0.0018, 0.0050), radius + 0.0008, 0.0036, 24, [0.10, 0.10, 0.12, 1.0], 0.08, 0.65);
    append_cylinder_y(&mut m, Vec3::new(0.00127, pcb_top + 0.0095, 0.0050), radius, 0.0120, 28, cap_color, 0.90, 0.30);
    append_cylinder_y(&mut m, Vec3::new(0.00127, pcb_top + 0.0156, 0.0050), radius * 0.88, 0.0004, 24, [0.22, 0.24, 0.28, 1.0], 0.72, 0.45);
    append_blue_trimmer(&mut m, Vec3::new(-0.0035, pcb_top, -0.0068));
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.01270, pcb_top);
    m
}

fn build_sound_ky038() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0078, 0.0008, 0.0145), [0.68, 0.12, 0.14, 1.0], 0.08, 0.56, 0.0);
    append_blue_trimmer(&mut m, Vec3::new(0.00127, pcb_top, -0.0015));
    // Electret condenser mic capsule facing +Z
    append_cylinder_z(&mut m, Vec3::new(0.00127, pcb_top + 0.0050, 0.0110), 0.0046, 0.0068, 24, [0.84, 0.86, 0.90, 1.0], 0.92, 0.22);
    append_cylinder_z(&mut m, Vec3::new(0.00127, pcb_top + 0.0050, 0.0145), 0.0038, 0.00025, 24, [0.09, 0.09, 0.10, 1.0], 0.05, 0.88);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.01016, pcb_top);
    m
}

fn build_ir_obstacle() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.0, 0.0008, 0.0), Vec3::new(0.0072, 0.0008, 0.0138), [0.08, 0.28, 0.66, 1.0], 0.08, 0.56, 0.0);
    append_blue_trimmer(&mut m, Vec3::new(0.0, pcb_top, -0.0018));
    // Dual forward IR LEDs (clear emitter + dark receiver)
    append_cylinder_z(&mut m, Vec3::new(-0.0030, pcb_top + 0.0028, 0.0145), 0.0023, 0.0060, 18, [0.86, 0.90, 0.96, 1.0], 0.06, 0.18);
    append_cylinder_z(&mut m, Vec3::new(0.0030, pcb_top + 0.0028, 0.0145), 0.0023, 0.0060, 18, [0.08, 0.08, 0.12, 1.0], 0.12, 0.20);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254], -0.01016, pcb_top);
    m
}

fn build_soil_moisture() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let gold = [0.88, 0.72, 0.24, 1.0];
    // Top comparator module body
    m.append_box(Vec3::new(0.00127, 0.0008, -0.0080), Vec3::new(0.0082, 0.0008, 0.0078), [0.10, 0.42, 0.28, 1.0], 0.08, 0.56, 0.0);
    append_blue_trimmer(&mut m, Vec3::new(0.00127, pcb_top, -0.0055));
    // Dual resistive probe prongs extending toward +Z
    m.append_box(Vec3::new(-0.0032, 0.0008, 0.0095), Vec3::new(0.0024, 0.0008, 0.0115), gold, 0.88, 0.24, 0.0);
    m.append_box(Vec3::new(0.0057, 0.0008, 0.0095), Vec3::new(0.0024, 0.0008, 0.0115), gold, 0.88, 0.24, 0.0);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.01270, pcb_top);
    m
}

fn build_rain_drop() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    let silver = [0.82, 0.86, 0.90, 1.0];
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0145, 0.0008, 0.0170), [0.08, 0.26, 0.56, 1.0], 0.08, 0.56, 0.0);
    // Interleaved silver rain sensing comb traces
    for i in 0..7 {
        let x = -0.0102 + i as f32 * 0.0038;
        m.append_box(Vec3::new(x, pcb_top + 0.00008, 0.0035), Vec3::new(0.00065, 0.00008, 0.0110), silver, 0.92, 0.20, 0.0);
    }
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.01270, pcb_top);
    m
}

fn build_ds3231_rtc() -> CpuMesh {
    let mut m = CpuMesh::default();
    let pcb_top = 0.0016;
    m.append_box(Vec3::new(0.00127, 0.0008, 0.0), Vec3::new(0.0110, 0.0008, 0.0175), [0.08, 0.22, 0.58, 1.0], 0.08, 0.56, 0.0);
    // CR2032 silver coin battery cell
    append_cylinder_y(&mut m, Vec3::new(0.00127, pcb_top + 0.0022, 0.0042), 0.0096, 0.0034, 28, [0.84, 0.86, 0.90, 1.0], 0.94, 0.18);
    // DS3231 SOIC-16 chip
    m.append_box(Vec3::new(-0.0032, pcb_top + 0.00085, -0.0080), Vec3::new(0.0036, 0.00085, 0.0024), [0.08, 0.09, 0.10, 1.0], 0.10, 0.45, 0.0);
    append_pin_header_row(&mut m, &[-0.00254, 0.0, 0.00254, 0.00508], -0.01270, pcb_top);
    m
}

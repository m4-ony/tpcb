use glam::{Quat, Vec3};
use tpcb_core::{AssetRegistry, Project, WireEndpoint};

#[derive(Debug, Clone, Copy)]
pub struct Aabb3D {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb3D {
    pub fn from_segment(a: Vec3, b: Vec3, radius: f32) -> Self {
        let pad = Vec3::splat(radius);
        Self {
            min: a.min(b) - pad,
            max: a.max(b) + pad,
        }
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
            && self.min.z < other.max.z
            && self.max.z > other.min.z
    }

    pub fn contains_padded(&self, p: Vec3, pad: f32) -> bool {
        p.x >= self.min.x - pad
            && p.x <= self.max.x + pad
            && p.y >= self.min.y - pad
            && p.y <= self.max.y + pad
            && p.z >= self.min.z - pad
            && p.z <= self.max.z + pad
    }
}

pub fn board_hitbox(board_id: &str) -> Aabb3D {
    match board_id {
        "arduino-uno" => Aabb3D {
            min: Vec3::new(-0.0275, 0.0, -0.0365),
            max: Vec3::new(0.0275, 0.0135, 0.0355),
        },
        "arduino-nano" => Aabb3D {
            min: Vec3::new(-0.0102, 0.0, -0.0235),
            max: Vec3::new(0.0102, 0.0085, 0.0255),
        },
        "rp2040-pico" => Aabb3D {
            min: Vec3::new(-0.0115, 0.0, -0.0265),
            max: Vec3::new(0.0115, 0.0085, 0.0270),
        },
        "stm32-bluepill" => Aabb3D {
            min: Vec3::new(-0.0124, 0.0, -0.0275),
            max: Vec3::new(0.0124, 0.0085, 0.0280),
        },
        "waveshare-rp2040-zero" => Aabb3D {
            min: Vec3::new(-0.0100, 0.0, -0.0150),
            max: Vec3::new(0.0100, 0.0085, 0.0180),
        },
        _ => Aabb3D {
            min: Vec3::new(-0.0155, 0.0, -0.0270),
            max: Vec3::new(0.0155, 0.0085, 0.0275),
        },
    }
}

pub fn component_local_bounds(comp_id: &str) -> (Vec3, Vec3) {
    match comp_id {
        "led-red" | "led-green" | "led-blue" | "led-yellow" => (
            Vec3::new(-0.0020, 0.0, -0.0032),
            Vec3::new(0.0046, 0.0135, 0.0032),
        ),
        "led-rgb" => (
            Vec3::new(-0.0034, 0.0, -0.0036),
            Vec3::new(0.0060, 0.0138, 0.0036),
        ),
        "button" => (
            Vec3::new(-0.0012, 0.0, -0.0038),
            Vec3::new(0.0063, 0.0072, 0.0038),
        ),
        "joystick-ky023" => (
            Vec3::new(-0.0135, 0.0, -0.0175),
            Vec3::new(0.0135, 0.0250, 0.0175),
        ),
        "resistor-220" => (
            Vec3::new(-0.0058, 0.0, -0.0022),
            Vec3::new(0.0058, 0.0045, 0.0022),
        ),
        "oled-ssd1306" => (
            Vec3::new(-0.0130, 0.0, -0.0140),
            Vec3::new(0.0155, 0.0065, 0.0140),
        ),
        "servo-sg90" => (
            Vec3::new(-0.0165, 0.0, -0.0068),
            Vec3::new(0.0165, 0.0230, 0.0092),
        ),
        "potentiometer-10k" => (
            Vec3::new(-0.0055, 0.0, -0.0055),
            Vec3::new(0.0055, 0.0215, 0.0065),
        ),
        "buzzer-piezo" => (
            Vec3::new(-0.0040, 0.0, -0.0065),
            Vec3::new(0.0092, 0.0102, 0.0065),
        ),
        "dht22" => (
            Vec3::new(-0.0080, 0.0, -0.0045),
            Vec3::new(0.0080, 0.0168, 0.0045),
        ),
        "hcsr04" => (
            Vec3::new(-0.0215, 0.0, -0.0020),
            Vec3::new(0.0240, 0.0215, 0.0128),
        ),
        "relay-5v" => (
            Vec3::new(-0.0135, 0.0, -0.0175),
            Vec3::new(0.0135, 0.0180, 0.0175),
        ),
        "bme280" | "bmp280" => (
            Vec3::new(-0.0062, 0.0, -0.0072),
            Vec3::new(0.0088, 0.0070, 0.0072),
        ),
        "ds18b20" | "hall-a3144" => (
            Vec3::new(-0.0035, 0.0, -0.0032),
            Vec3::new(0.0035, 0.0092, 0.0024),
        ),
        "pir-hcsr501" => (
            Vec3::new(-0.0165, 0.0, -0.0128),
            Vec3::new(0.0165, 0.0155, 0.0128),
        ),
        "mpu6050" => (
            Vec3::new(-0.0108, 0.0, -0.0092),
            Vec3::new(0.0108, 0.0070, 0.0092),
        ),
        "ldr-photoresistor" => (
            Vec3::new(-0.0065, 0.0, -0.0140),
            Vec3::new(0.0090, 0.0085, 0.0172),
        ),
        "bh1750" => (
            Vec3::new(-0.0082, 0.0, -0.0075),
            Vec3::new(0.0108, 0.0070, 0.0075),
        ),
        "vl53l0x" => (
            Vec3::new(-0.0098, 0.0, -0.0075),
            Vec3::new(0.0098, 0.0070, 0.0075),
        ),
        "mq2-gas" | "mq135-air" => (
            Vec3::new(-0.0096, 0.0, -0.0165),
            Vec3::new(0.0122, 0.0180, 0.0165),
        ),
        "sound-ky038" => (
            Vec3::new(-0.0068, 0.0, -0.0150),
            Vec3::new(0.0094, 0.0115, 0.0152),
        ),
        "ir-obstacle-fc51" => (
            Vec3::new(-0.0075, 0.0, -0.0142),
            Vec3::new(0.0075, 0.0080, 0.0180),
        ),
        "soil-moisture" => (
            Vec3::new(-0.0072, 0.0, -0.0162),
            Vec3::new(0.0098, 0.0075, 0.0215),
        ),
        "rain-drop" => (
            Vec3::new(-0.0135, 0.0, -0.0175),
            Vec3::new(0.0162, 0.0070, 0.0175),
        ),
        "ds3231-rtc" => (
            Vec3::new(-0.0100, 0.0, -0.0180),
            Vec3::new(0.0126, 0.0075, 0.0180),
        ),
        _ => (
            Vec3::new(-0.0050, 0.0, -0.0050),
            Vec3::new(0.0050, 0.0120, 0.0050),
        ),
    }
}

pub fn component_hitbox(comp_id: &str, pos: [f32; 3], rot_deg: f32) -> Aabb3D {
    let (lmin, lmax) = component_local_bounds(comp_id);
    let rot = Quat::from_rotation_y(rot_deg.to_radians());
    let base = Vec3::from_array(pos);
    let corners = [
        Vec3::new(lmin.x, lmin.y, lmin.z),
        Vec3::new(lmax.x, lmin.y, lmin.z),
        Vec3::new(lmin.x, lmax.y, lmin.z),
        Vec3::new(lmax.x, lmax.y, lmin.z),
        Vec3::new(lmin.x, lmin.y, lmax.z),
        Vec3::new(lmax.x, lmin.y, lmax.z),
        Vec3::new(lmin.x, lmax.y, lmax.z),
        Vec3::new(lmax.x, lmax.y, lmax.z),
    ];
    let mut wmin = Vec3::splat(f32::INFINITY);
    let mut wmax = Vec3::splat(f32::NEG_INFINITY);
    for c in corners {
        let wp = base + rot * c;
        wmin = wmin.min(wp);
        wmax = wmax.max(wp);
    }
    Aabb3D {
        min: wmin,
        max: wmax,
    }
}

use crate::mesh::{
    PERFBOARD_BOTTOM_Y, PERFBOARD_PITCH, PERFBOARD_TOP_Y, compute_wire_spline, wire_hitboxes,
    wire_housing_aabb,
};

/// Resolves a wire endpoint to `(pad_pos, plug_pos)`.
/// Jumper wires plug directly into the chosen endpoint (no automatic grey solder bridges are
/// generated — users draw solder traces themselves on the perfboard).
pub fn resolve_wire_plug(
    ep: &WireEndpoint,
    project: &Project,
    registry: &AssetRegistry,
    _obstacles: &[Aabb3D],
) -> Option<(Vec3, Vec3)> {
    let pad = project.scene.endpoint_world_pos(ep, registry)?;
    Some((pad, pad))
}

/// Checks whether a component pin is a board-level through-hole lead (which sits inside a
/// perfboard hole underneath the component body, rather than an elevated header pin like OLED/Servo/Relay).
pub fn is_through_hole_component_pin(
    ep: &WireEndpoint,
    project: &Project,
    registry: &AssetRegistry,
) -> bool {
    if let WireEndpoint::ComponentPin {
        instance_id,
        pin_id,
    } = ep
        && let Some(inst) = project
            .scene
            .components
            .iter()
            .find(|c| c.instance_id == *instance_id)
        && let Some(def) = registry.component(&inst.comp_id)
        && let Some(pin) = def.find_pin(pin_id)
        && let Some(anchor) = def.pin_anchor(pin)
    {
        return anchor.pos[1] < 0.0015;
    }
    false
}

/// Converts a `SolderTrace` to its world-space AABB hitbox for picking.
pub fn solder_trace_hitbox(trace: &tpcb_core::SolderTrace) -> Aabb3D {
    let y = if trace.bottom_side {
        PERFBOARD_BOTTOM_Y - 0.00022
    } else {
        PERFBOARD_TOP_Y + 0.00022
    };
    let a = Vec3::new(
        trace.from_hx as f32 * PERFBOARD_PITCH,
        y,
        trace.from_hz as f32 * PERFBOARD_PITCH,
    );
    let b = Vec3::new(
        trace.to_hx as f32 * PERFBOARD_PITCH,
        y,
        trace.to_hz as f32 * PERFBOARD_PITCH,
    );
    Aabb3D {
        min: a.min(b) - Vec3::new(0.00085, 0.00035, 0.00085),
        max: a.max(b) + Vec3::new(0.00085, 0.00035, 0.00085),
    }
}

#[derive(Debug, Clone)]
pub struct RoutedWire {
    pub wire_id: u64,
    pub from_pad: Vec3,
    pub from_plug: Vec3,
    pub to_pad: Vec3,
    pub to_plug: Vec3,
    pub centers: Vec<Vec3>,
    pub hitboxes: Vec<Aabb3D>,
}

/// Routes all wires sequentially against board, component, and previously routed wire hitboxes so
/// cables never clip through components or other cables.
pub fn route_scene_wires(
    project: &Project,
    registry: &AssetRegistry,
    ignore_component_id: Option<u64>,
) -> (Vec<RoutedWire>, Vec<Aabb3D>) {
    let mut obstacles = Vec::with_capacity(project.scene.components.len() + 1);
    obstacles.push(board_hitbox(&project.scene.board_id));
    for inst in &project.scene.components {
        if Some(inst.instance_id) == ignore_component_id {
            continue;
        }
        obstacles.push(component_hitbox(&inst.comp_id, inst.position, inst.rotation_deg));
    }

    let mut routed = Vec::with_capacity(project.scene.wires.len());
    for wire in &project.scene.wires {
        if let Some(ignore_id) = ignore_component_id {
            let touches_ignored = matches!(wire.from, WireEndpoint::ComponentPin { instance_id, .. } if instance_id == ignore_id)
                || matches!(wire.to, WireEndpoint::ComponentPin { instance_id, .. } if instance_id == ignore_id);
            if touches_ignored {
                continue;
            }
        }

        let Some((from_pad, from_plug)) = resolve_wire_plug(&wire.from, project, registry, &obstacles) else {
            continue;
        };
        let mut temp_obs = obstacles.clone();
        temp_obs.push(wire_housing_aabb(from_plug));
        let Some((to_pad, to_plug)) = resolve_wire_plug(&wire.to, project, registry, &temp_obs) else {
            continue;
        };

        let centers = compute_wire_spline(from_plug, to_plug, &obstacles);
        let hbs = wire_hitboxes(from_plug, to_plug, &centers);
        obstacles.extend_from_slice(&hbs);
        routed.push(RoutedWire {
            wire_id: wire.id,
            from_pad,
            from_plug,
            to_pad,
            to_plug,
            centers,
            hitboxes: hbs,
        });
    }
    (routed, obstacles)
}

/// Checks whether a wire plug placed at `endpoint` (e.g. a perfboard hole) collides with any
/// existing component, board, or other wire plug housing.
pub fn can_place_wire_endpoint(
    ep: &WireEndpoint,
    project: &Project,
    registry: &AssetRegistry,
) -> bool {
    let (_, obstacles) = route_scene_wires(project, registry, None);
    let Some((_, plug)) = resolve_wire_plug(ep, project, registry, &obstacles) else {
        return false;
    };
    match ep {
        WireEndpoint::PerfboardHole { .. } => {
            let housing = wire_housing_aabb(plug);
            !obstacles.iter().any(|o| housing.intersects(o))
        }
        WireEndpoint::ComponentPin { .. } => {
            if is_through_hole_component_pin(ep, project, registry) {
                // Through-hole leads sit under the component body; connect them with a manual solder trace to a free hole
                false
            } else {
                let housing = wire_housing_aabb(plug);
                // Allow plugging onto elevated header pins unless another wire housing already occupies that pin
                let (routed, _) = route_scene_wires(project, registry, None);
                !routed
                    .iter()
                    .any(|rw| rw.hitboxes.iter().take(2).any(|h| housing.intersects(h)))
            }
        }
        WireEndpoint::BoardPin { .. } => true,
    }
}

pub fn can_place_component(
    comp_id: &str,
    candidate_pos: [f32; 3],
    rot_deg: f32,
    ignore_instance_id: Option<u64>,
    project: &Project,
    registry: &AssetRegistry,
) -> bool {
    let cand = component_hitbox(comp_id, candidate_pos, rot_deg);
    if cand.intersects(&board_hitbox(&project.scene.board_id)) {
        return false;
    }
    for other in &project.scene.components {
        if Some(other.instance_id) == ignore_instance_id {
            continue;
        }
        let ohb = component_hitbox(&other.comp_id, other.position, other.rotation_deg);
        if cand.intersects(&ohb) {
            return false;
        }
    }
    // Also prevent placing/moving a component onto existing jumper wires / Dupont housings
    let (routed_wires, _) = route_scene_wires(project, registry, ignore_instance_id);
    for rw in &routed_wires {
        for whb in &rw.hitboxes {
            if cand.intersects(whb) {
                return false;
            }
        }
    }
    true
}

pub fn collect_scene_hitboxes(project: &Project, registry: &AssetRegistry) -> Vec<Aabb3D> {
    let (_, obstacles) = route_scene_wires(project, registry, None);
    obstacles
}

#[derive(Debug, Clone, PartialEq)]
pub enum PickTarget {
    BoardPin {
        pin_id: u32,
        world_pos: Vec3,
    },
    ComponentPin {
        instance_id: u64,
        pin_id: String,
        world_pos: Vec3,
    },
    ComponentBody {
        instance_id: u64,
        world_pos: Vec3,
    },
    Wire {
        wire_id: u64,
        world_pos: Vec3,
    },
    SolderTrace {
        trace_id: u64,
        world_pos: Vec3,
    },
}

impl PickTarget {
    pub fn as_wire_endpoint(&self) -> Option<WireEndpoint> {
        match self {
            Self::BoardPin { pin_id, .. } => Some(WireEndpoint::BoardPin { pin_id: *pin_id }),
            Self::ComponentPin {
                instance_id,
                pin_id,
                ..
            } => Some(WireEndpoint::ComponentPin {
                instance_id: *instance_id,
                pin_id: pin_id.clone(),
            }),
            Self::ComponentBody { .. } | Self::Wire { .. } | Self::SolderTrace { .. } => None,
        }
    }
}

pub fn ray_sphere_hit(orig: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = orig - center;
    let b = oc.dot(dir);
    let c = oc.dot(oc) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let sqrt_d = disc.sqrt();
    let t1 = -b - sqrt_d;
    let t2 = -b + sqrt_d;
    if t1 > 0.0001 {
        Some(t1)
    } else if t2 > 0.0001 {
        Some(t2)
    } else {
        None
    }
}

pub fn ray_aabb_hit(orig: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let inv = Vec3::new(
        if dir.x.abs() > 1e-6 { 1.0 / dir.x } else { f32::INFINITY },
        if dir.y.abs() > 1e-6 { 1.0 / dir.y } else { f32::INFINITY },
        if dir.z.abs() > 1e-6 { 1.0 / dir.z } else { f32::INFINITY },
    );
    let t1 = (min - orig) * inv;
    let t2 = (max - orig) * inv;
    let tmin_v = t1.min(t2);
    let tmax_v = t1.max(t2);
    let tmin = tmin_v.x.max(tmin_v.y).max(tmin_v.z);
    let tmax = tmax_v.x.min(tmax_v.y).min(tmax_v.z);
    if tmax >= tmin.max(0.0001) {
        Some(tmin.max(0.0001))
    } else {
        None
    }
}

pub fn ray_plane_y(orig: Vec3, dir: Vec3, plane_y: f32) -> Option<Vec3> {
    if dir.y.abs() < 1e-5 {
        return None;
    }
    let t = (plane_y - orig.y) / dir.y;
    if t > 0.0 {
        Some(orig + dir * t)
    } else {
        None
    }
}

pub fn snap_perfboard_hole_coords(p: Vec3, cols: u32, rows: u32) -> (i32, i32) {
    let max_x = ((cols.clamp(20, 100) / 2) as i32) - 1;
    let max_z = ((rows.clamp(16, 80) / 2) as i32) - 1;
    let hx = (p.x / PERFBOARD_PITCH).round().clamp(-max_x as f32, max_x as f32) as i32;
    let hz = (p.z / PERFBOARD_PITCH).round().clamp(-max_z as f32, max_z as f32) as i32;
    (hx, hz)
}

pub fn snap_perfboard_hole(p: Vec3, cols: u32, rows: u32) -> [f32; 3] {
    let (hx, hz) = snap_perfboard_hole_coords(p, cols, rows);
    [hx as f32 * PERFBOARD_PITCH, 0.0, hz as f32 * PERFBOARD_PITCH]
}

pub fn pick_scene(
    orig: Vec3,
    dir: Vec3,
    project: &Project,
    registry: &AssetRegistry,
) -> Option<PickTarget> {
    let pin_hit_radius = 0.00145;
    let mut best_pin: Option<(f32, PickTarget)> = None;

    // 1. Check Board Pin Anchors
    if let Some(board) = registry.board(&project.scene.board_id) {
        for pin in &board.pins {
            if let Some(anchor) = board.pin_anchor(pin) {
                let pos = anchor.position();
                if let Some(t) = ray_sphere_hit(orig, dir, pos, pin_hit_radius)
                    && best_pin.as_ref().is_none_or(|(best_t, _)| t < *best_t)
                {
                    best_pin = Some((
                        t,
                        PickTarget::BoardPin {
                            pin_id: pin.id,
                            world_pos: pos,
                        },
                    ));
                }
            }
        }
    }

    // 2. Check Component Pin Anchors
    for inst in &project.scene.components {
        if let Some(def) = registry.component(&inst.comp_id) {
            for pin in &def.pins {
                if let Some(anchor) = def.pin_anchor(pin) {
                    let pos = inst.world_pin_pos(anchor.position());
                    if let Some(t) = ray_sphere_hit(orig, dir, pos, pin_hit_radius)
                        && best_pin.as_ref().is_none_or(|(best_t, _)| t < *best_t)
                    {
                        best_pin = Some((
                            t,
                            PickTarget::ComponentPin {
                                instance_id: inst.instance_id,
                                pin_id: pin.id.clone(),
                                world_pos: pos,
                            },
                        ));
                    }
                }
            }
        }
    }

    // Prioritize pin hits so wiring on top of components feels crisp & reliable
    if let Some((_, target)) = best_pin {
        return Some(target);
    }

    // 3. Check Component Bodies (transformed into component local space)
    let mut best_body: Option<(f32, PickTarget)> = None;
    for inst in &project.scene.components {
        let center = Vec3::from_array(inst.position);
        let inv_rot = Quat::from_rotation_y(-inst.rotation_deg.to_radians());
        let local_orig = inv_rot * (orig - center);
        let local_dir = inv_rot * dir;

        let (min, max) = component_local_bounds(&inst.comp_id);

        if let Some(t) = ray_aabb_hit(local_orig, local_dir, min, max)
            && best_body.as_ref().is_none_or(|(best_t, _)| t < *best_t)
        {
            best_body = Some((
                t,
                PickTarget::ComponentBody {
                    instance_id: inst.instance_id,
                    world_pos: center,
                },
            ));
        }
    }

    // 4. Check Jumper Wire Hitboxes (Dupont housings + spline tube segments)
    let (routed_wires, _) = route_scene_wires(project, registry, None);
    for rw in &routed_wires {
        for hb in &rw.hitboxes {
            if let Some(t) = ray_aabb_hit(orig, dir, hb.min, hb.max)
                && best_body.as_ref().is_none_or(|(best_t, _)| t < *best_t)
            {
                best_body = Some((
                    t,
                    PickTarget::Wire {
                        wire_id: rw.wire_id,
                        world_pos: (hb.min + hb.max) * 0.5,
                    },
                ));
            }
        }
    }

    // 5. Check Manual Solder Traces
    for trace in &project.scene.traces {
        let hb = solder_trace_hitbox(trace);
        if let Some(t) = ray_aabb_hit(orig, dir, hb.min, hb.max)
            && best_body.as_ref().is_none_or(|(best_t, _)| t < *best_t)
        {
            best_body = Some((
                t,
                PickTarget::SolderTrace {
                    trace_id: trace.id,
                    world_pos: (hb.min + hb.max) * 0.5,
                },
            ));
        }
    }

    best_body.map(|(_, target)| target)
}

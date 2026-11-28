use glam::{Quat, Vec3};
use tpcb_core::{AssetRegistry, Project, WireEndpoint};

#[derive(Debug, Clone, Copy)]
pub struct Aabb3D {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb3D {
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

pub fn can_place_component(
    comp_id: &str,
    candidate_pos: [f32; 3],
    rot_deg: f32,
    ignore_instance_id: Option<u64>,
    project: &Project,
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
    true
}

pub fn collect_scene_hitboxes(project: &Project) -> Vec<Aabb3D> {
    let mut out = Vec::with_capacity(project.scene.components.len() + 1);
    out.push(board_hitbox(&project.scene.board_id));
    for inst in &project.scene.components {
        out.push(component_hitbox(&inst.comp_id, inst.position, inst.rotation_deg));
    }
    out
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
            Self::ComponentBody { .. } => None,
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

use crate::mesh::PERFBOARD_PITCH;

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
    let mut best_comp: Option<(f32, PickTarget)> = None;
    for inst in &project.scene.components {
        let center = Vec3::from_array(inst.position);
        let inv_rot = Quat::from_rotation_y(-inst.rotation_deg.to_radians());
        let local_orig = inv_rot * (orig - center);
        let local_dir = inv_rot * dir;

        let (min, max) = component_local_bounds(&inst.comp_id);

        if let Some(t) = ray_aabb_hit(local_orig, local_dir, min, max)
            && best_comp.as_ref().is_none_or(|(best_t, _)| t < *best_t)
        {
            best_comp = Some((
                t,
                PickTarget::ComponentBody {
                    instance_id: inst.instance_id,
                    world_pos: center,
                },
            ));
        }
    }

    best_comp.map(|(_, target)| target)
}

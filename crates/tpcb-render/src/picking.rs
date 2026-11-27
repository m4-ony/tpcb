use glam::{Quat, Vec3};
use tpcb_core::{AssetRegistry, Project, WireEndpoint};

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

pub fn snap_grid_1_27mm(p: Vec3) -> [f32; 3] {
    let step = 0.00127; // 1.27mm half-header grid
    let x = ((p.x / step).round() * step).clamp(-0.095, 0.095);
    let z = ((p.z / step).round() * step).clamp(-0.095, 0.095);
    [x, 0.0, z]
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

        let (half_x, half_y, half_z) = match inst.comp_id.as_str() {
            "oled-ssd1306" => (0.014, 0.005, 0.014),
            "servo-sg90" => (0.015, 0.021, 0.008),
            "resistor-220" => (0.006, 0.004, 0.0025),
            _ => (0.0048, 0.011, 0.0048),
        };
        let min = Vec3::new(-half_x, 0.0, -half_z);
        let max = Vec3::new(half_x, half_y, half_z);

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

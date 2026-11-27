use std::collections::BTreeMap;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PinKind {
    #[default]
    Gpio,
    Power,
    Ground,
    Adc,
    InputOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Anchor {
    pub pos: [f32; 3],
    #[serde(default = "default_normal")]
    pub normal: [f32; 3],
}

fn default_normal() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}

impl Anchor {
    pub fn position(&self) -> Vec3 {
        Vec3::from_array(self.pos)
    }

    pub fn normal_vec(&self) -> Vec3 {
        Vec3::from_array(self.normal)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardPin {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub kind: PinKind,
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub functions: Vec<String>,
    #[serde(default)]
    pub bus: Option<String>,
    #[serde(default)]
    pub voltage: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusDef {
    pub name: String,
    pub protocol: String,
    pub pins: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerSpec {
    #[serde(default = "default_logic_v")]
    pub logic_v: f32,
    pub vin: f32,
    pub max_ma: u32,
}

fn default_logic_v() -> f32 {
    3.3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardDef {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub model: String,
    pub pins: Vec<BoardPin>,
    #[serde(default)]
    pub buses: Vec<BusDef>,
    pub power: PowerSpec,
    pub anchors: BTreeMap<String, Anchor>,
}

impl BoardDef {
    pub fn find_pin(&self, pin_id: u32) -> Option<&BoardPin> {
        self.pins.iter().find(|p| p.id == pin_id)
    }

    pub fn find_pin_by_name(&self, name: &str) -> Option<&BoardPin> {
        let needle = name.trim();
        self.pins.iter().find(|p| {
            p.name.eq_ignore_ascii_case(needle)
                || format!("GPIO{}", p.id).eq_ignore_ascii_case(needle)
                || format!("D{}", p.id).eq_ignore_ascii_case(needle)
        })
    }

    pub fn pin_anchor(&self, pin: &BoardPin) -> Option<&Anchor> {
        if let Some(key) = &pin.anchor
            && let Some(anchor) = self.anchors.get(key)
        {
            return Some(anchor);
        }
        let lower = pin.name.to_lowercase();
        self.anchors.get(&lower)
    }
}

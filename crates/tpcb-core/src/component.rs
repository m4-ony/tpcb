use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use crate::board::Anchor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentCategory {
    Led,
    Switch,
    Display,
    Sensor,
    Actuator,
    Passive,
    Power,
}

impl ComponentCategory {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Led => "LEDs",
            Self::Switch => "Taster / Schalter",
            Self::Display => "Displays",
            Self::Sensor => "Sensoren",
            Self::Actuator => "Aktoren",
            Self::Passive => "Passiv",
            Self::Power => "Spannung",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PinRole {
    #[default]
    Signal,
    Anode,
    Cathode,
    Red,
    Green,
    Blue,
    Vcc,
    Gnd,
    Sda,
    Scl,
    TerminalA,
    TerminalB,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentPin {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub role: PinRole,
    #[serde(default)]
    pub anchor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimType {
    Led,
    RgbLed,
    Button,
    Display,
    Sensor,
    Servo,
    Resistor,
    Capacitor,
    Relay,
    Motor,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSpec {
    #[serde(rename = "type")]
    pub kind: SimType,
    #[serde(default = "default_vf")]
    pub forward_voltage: f32,
    #[serde(default = "default_if")]
    pub forward_current_ma: f32,
    #[serde(default = "default_color")]
    pub color: [f32; 3],
    #[serde(default = "default_glow")]
    pub glow_intensity: f32,
    #[serde(default)]
    pub resistance_ohm: Option<f32>,
}

fn default_vf() -> f32 {
    2.0
}
fn default_if() -> f32 {
    20.0
}
fn default_color() -> [f32; 3] {
    [1.0, 0.2, 0.2]
}
fn default_glow() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentDef {
    pub id: String,
    pub name: String,
    pub category: ComponentCategory,
    pub model: String,
    pub pins: Vec<ComponentPin>,
    pub sim: SimSpec,
    pub anchors: BTreeMap<String, Anchor>,
}

impl ComponentDef {
    pub fn find_pin(&self, pin_id: &str) -> Option<&ComponentPin> {
        self.pins.iter().find(|p| p.id == pin_id)
    }

    pub fn pin_anchor(&self, pin: &ComponentPin) -> Option<&Anchor> {
        if let Some(key) = &pin.anchor
            && let Some(a) = self.anchors.get(key)
        {
            return Some(a);
        }
        self.anchors.get(&pin.id)
    }
}

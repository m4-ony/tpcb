use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::board::PinKind;
use crate::component::PinRole;
use crate::error::{Result, TpcbError};
use crate::registry::AssetRegistry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CodeLanguage {
    #[default]
    ArduinoCpp,
    MicroPython,
    Rust,
}

impl CodeLanguage {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::ArduinoCpp => "Arduino C/C++",
            Self::MicroPython => "MicroPython",
            Self::Rust => "Embedded Rust",
        }
    }

    pub fn default_filename(self) -> &'static str {
        match self {
            Self::ArduinoCpp => "main.ino",
            Self::MicroPython => "main.py",
            Self::Rust => "main.rs",
        }
    }

    pub fn from_filename(name: &str) -> Self {
        if name.ends_with(".py") {
            Self::MicroPython
        } else if name.ends_with(".rs") {
            Self::Rust
        } else {
            Self::ArduinoCpp
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub format_version: u32,
    pub app_version: String,
    pub name: String,
    pub author: String,
    pub description: String,
}

impl Default for ProjectManifest {
    fn default() -> Self {
        Self {
            format_version: 1,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            name: "ESP32 Blink Starter".to_string(),
            author: "T-PCB User".to_string(),
            description: "Interactive 3D microcontroller simulation project".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedComponent {
    pub instance_id: u64,
    pub comp_id: String,
    pub label: String,
    pub position: [f32; 3],
    pub rotation_deg: f32,
    #[serde(default)]
    pub pressed: bool,
    /// Normalized interactive value in `0.0..=1.0` (e.g. potentiometer wiper position).
    #[serde(default = "default_component_value")]
    pub value: f32,
}

fn default_component_value() -> f32 {
    0.5
}

impl PlacedComponent {
    pub fn world_pin_pos(&self, local_anchor: Vec3) -> Vec3 {
        let rot = Quat::from_rotation_y(self.rotation_deg.to_radians());
        Vec3::from_array(self.position) + rot * local_anchor
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireEndpoint {
    BoardPin { pin_id: u32 },
    ComponentPin { instance_id: u64, pin_id: String },
    PerfboardHole { hx: i32, hz: i32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub id: u64,
    pub from: WireEndpoint,
    pub to: WireEndpoint,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolderTrace {
    pub id: u64,
    pub from_hx: i32,
    pub from_hz: i32,
    pub to_hx: i32,
    pub to_hz: i32,
    /// `true` = underside of the perfboard (classic solder bridge), `false` = top side.
    #[serde(default = "default_trace_bottom")]
    pub bottom_side: bool,
}

fn default_trace_bottom() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneState {
    pub board_id: String,
    #[serde(default = "default_perfboard_cols")]
    pub perfboard_cols: u32,
    #[serde(default = "default_perfboard_rows")]
    pub perfboard_rows: u32,
    pub components: Vec<PlacedComponent>,
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub traces: Vec<SolderTrace>,
    pub next_id: u64,
}

fn default_perfboard_cols() -> u32 {
    50
}

fn default_perfboard_rows() -> u32 {
    36
}

impl Default for SceneState {
    fn default() -> Self {
        Self {
            board_id: "esp32-devkit-v1".to_string(),
            perfboard_cols: default_perfboard_cols(),
            perfboard_rows: default_perfboard_rows(),
            components: Vec::new(),
            wires: Vec::new(),
            traces: Vec::new(),
            next_id: 1,
        }
    }
}

impl SceneState {
    pub fn perfboard_half_x(&self) -> f32 {
        (self.perfboard_cols.clamp(20, 100) as f32) * 0.5 * 0.00254
    }

    pub fn perfboard_half_z(&self) -> f32 {
        (self.perfboard_rows.clamp(16, 80) as f32) * 0.5 * 0.00254
    }
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_component(&mut self, comp_id: &str, label_prefix: &str, position: [f32; 3]) -> u64 {
        let id = self.alloc_id();
        let count = self.components.iter().filter(|c| c.comp_id == comp_id).count() + 1;
        let label = format!("{label_prefix} #{count}");
        self.components.push(PlacedComponent {
            instance_id: id,
            comp_id: comp_id.to_string(),
            label,
            position,
            rotation_deg: 0.0,
            pressed: false,
            value: default_component_value(),
        });
        id
    }

    pub fn remove_component(&mut self, instance_id: u64) {
        self.components.retain(|c| c.instance_id != instance_id);
        self.wires.retain(|w| {
            !matches!(w.from, WireEndpoint::ComponentPin { instance_id: id, .. } if id == instance_id)
                && !matches!(w.to, WireEndpoint::ComponentPin { instance_id: id, .. } if id == instance_id)
        });
    }

    pub fn add_wire(&mut self, from: WireEndpoint, to: WireEndpoint, color: [f32; 3]) -> Option<u64> {
        if from == to {
            return None;
        }
        let exists = self
            .wires
            .iter()
            .any(|w| (w.from == from && w.to == to) || (w.from == to && w.to == from));
        if exists {
            return None;
        }
        let id = self.alloc_id();
        self.wires.push(Wire {
            id,
            from,
            to,
            color,
        });
        Some(id)
    }

    pub fn remove_wire(&mut self, wire_id: u64) {
        self.wires.retain(|w| w.id != wire_id);
    }

    pub fn add_trace(
        &mut self,
        from: (i32, i32),
        to: (i32, i32),
        bottom_side: bool,
    ) -> Option<u64> {
        if from == to {
            return None;
        }
        let exists = self.traces.iter().any(|t| {
            t.bottom_side == bottom_side
                && (((t.from_hx, t.from_hz) == from && (t.to_hx, t.to_hz) == to)
                    || ((t.from_hx, t.from_hz) == to && (t.to_hx, t.to_hz) == from))
        });
        if exists {
            return None;
        }
        let id = self.alloc_id();
        self.traces.push(SolderTrace {
            id,
            from_hx: from.0,
            from_hz: from.1,
            to_hx: to.0,
            to_hz: to.1,
            bottom_side,
        });
        Some(id)
    }

    pub fn remove_trace(&mut self, trace_id: u64) {
        self.traces.retain(|t| t.id != trace_id);
    }

    pub fn endpoint_world_pos(&self, ep: &WireEndpoint, registry: &AssetRegistry) -> Option<Vec3> {
        match ep {
            WireEndpoint::BoardPin { pin_id } => {
                let board = registry.board(&self.board_id)?;
                let pin = board.find_pin(*pin_id)?;
                let anchor = board.pin_anchor(pin)?;
                Some(anchor.position())
            }
            WireEndpoint::ComponentPin {
                instance_id,
                pin_id,
            } => {
                let inst = self.components.iter().find(|c| c.instance_id == *instance_id)?;
                let def = registry.component(&inst.comp_id)?;
                let pin = def.find_pin(pin_id)?;
                let anchor = def.pin_anchor(pin)?;
                Some(inst.world_pin_pos(anchor.position()))
            }
            WireEndpoint::PerfboardHole { hx, hz } => {
                Some(Vec3::new(*hx as f32 * 0.00254, 0.0002, *hz as f32 * 0.00254))
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeFile {
    pub filename: String,
    pub language: CodeLanguage,
    pub source: String,
}

impl Default for CodeFile {
    fn default() -> Self {
        Self {
            filename: "main.ino".to_string(),
            language: CodeLanguage::ArduinoCpp,
            source: DEFAULT_BLINK_CODE.to_string(),
        }
    }
}

pub const DEFAULT_BLINK_CODE: &str = r#"// T-PCB Starter: ESP32 Blink + Serial Telemetry
const int LED_PIN = 2;

void setup() {
    Serial.begin(115200);
    pinMode(LED_PIN, OUTPUT);
    Serial.println("T-PCB Simulation Ready!");
}

void loop() {
    digitalWrite(LED_PIN, HIGH);
    Serial.println("GPIO2 -> HIGH (LED ON)");
    delay(500);

    digitalWrite(LED_PIN, LOW);
    Serial.println("GPIO2 -> LOW  (LED OFF)");
    delay(500);
}
"#;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Project {
    pub manifest: ProjectManifest,
    pub scene: SceneState,
    pub code: CodeFile,
}

impl Project {
    pub fn starter_blink() -> Self {
        let mut proj = Self::default();
        // LED placed at hole (12, 3): anode at (12, 3), cathode at (13, 3)
        proj.scene
            .add_component("led-red", "LED Red", [0.03048, 0.0, 0.00762]);
        // Jumper wires plugged into adjacent perfboard holes (12, 5) and (13, 5)
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 2 },
            WireEndpoint::PerfboardHole { hx: 12, hz: 5 },
            [0.95, 0.25, 0.25],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 102 },
            WireEndpoint::PerfboardHole { hx: 13, hz: 5 },
            [0.25, 0.25, 0.30],
        );
        // Manual underside solder bridges connecting the LED leads to the jumper plug holes
        proj.scene.add_trace((12, 3), (12, 5), true);
        proj.scene.add_trace((13, 3), (13, 5), true);
        proj
    }

    pub fn starter_button_led() -> Self {
        let mut proj = Self::default();
        proj.manifest.name = "ESP32 Button Controlled LED".to_string();
        // LED at (13, 5): anode (13, 5), cathode (14, 5)
        proj.scene
            .add_component("led-red", "LED Red", [0.03302, 0.0, 0.01270]);
        // Button at (-13, 5): a (-13, 5), b (-11, 5)
        proj.scene
            .add_component("button", "Taster", [-0.03302, 0.0, 0.01270]);

        // LED on GPIO2 -> hole (13, 7) -> solder bridge -> anode (13, 5); Cathode (14, 5) -> (14, 7) -> GND
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 2 },
            WireEndpoint::PerfboardHole { hx: 13, hz: 7 },
            [0.95, 0.25, 0.25],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 102 },
            WireEndpoint::PerfboardHole { hx: 14, hz: 7 },
            [0.22, 0.22, 0.26],
        );
        proj.scene.add_trace((13, 5), (13, 7), true);
        proj.scene.add_trace((14, 5), (14, 7), true);

        // Button between GPIO4 and GND (INPUT_PULLUP) via underside solder bridges
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 4 },
            WireEndpoint::PerfboardHole { hx: -13, hz: 7 },
            [0.25, 0.75, 0.95],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 103 },
            WireEndpoint::PerfboardHole { hx: -11, hz: 7 },
            [0.22, 0.22, 0.26],
        );
        proj.scene.add_trace((-13, 5), (-13, 7), true);
        proj.scene.add_trace((-11, 5), (-11, 7), true);

        proj.code.source = r#"// T-PCB Example: Interactive Button + LED
const int LED_PIN = 2;
const int BTN_PIN = 4;

void setup() {
    Serial.begin(115200);
    pinMode(LED_PIN, OUTPUT);
    pinMode(BTN_PIN, INPUT_PULLUP);
    Serial.println("Druecke den Taster im Properties-Panel oder 3D-View!");
}

void loop() {
    int pressed = digitalRead(BTN_PIN);
    if (pressed == LOW) {
        digitalWrite(LED_PIN, HIGH);
    } else {
        digitalWrite(LED_PIN, LOW);
    }
    delay(40);
}
"#
        .to_string();
        proj
    }

    pub fn starter_rgb_pwm() -> Self {
        let mut proj = Self::default();
        proj.manifest.name = "ESP32 RGB LED PWM".to_string();
        // RGB LED at (14, 0): r=(13,0), cathode=(14,0), g=(15,0), b=(16,0)
        proj.scene
            .add_component("led-rgb", "RGB LED", [0.03556, 0.0, 0.0]);
        let servo_id = proj
            .scene
            .add_component("servo-sg90", "Servo SG90", [-0.03810, 0.0, -0.00508]);

        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 18 },
            WireEndpoint::PerfboardHole { hx: 13, hz: 2 },
            [0.95, 0.22, 0.22],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 19 },
            WireEndpoint::PerfboardHole { hx: 15, hz: 2 },
            [0.22, 0.90, 0.35],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 21 },
            WireEndpoint::PerfboardHole { hx: 16, hz: 2 },
            [0.25, 0.50, 0.98],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 102 },
            WireEndpoint::PerfboardHole { hx: 14, hz: 2 },
            [0.22, 0.22, 0.26],
        );
        proj.scene.add_trace((13, 0), (13, 2), true);
        proj.scene.add_trace((14, 0), (14, 2), true);
        proj.scene.add_trace((15, 0), (15, 2), true);
        proj.scene.add_trace((16, 0), (16, 2), true);

        // Servo signal on GPIO5, VCC on 5V (VIN), GND
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 5 },
            WireEndpoint::ComponentPin {
                instance_id: servo_id,
                pin_id: "pwm".to_string(),
            },
            [0.95, 0.65, 0.15],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 101 },
            WireEndpoint::ComponentPin {
                instance_id: servo_id,
                pin_id: "vcc".to_string(),
            },
            [0.90, 0.15, 0.15],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 103 },
            WireEndpoint::ComponentPin {
                instance_id: servo_id,
                pin_id: "gnd".to_string(),
            },
            [0.22, 0.22, 0.26],
        );

        proj.code.source = r#"// T-PCB Example: RGB Color Cycle + Servo Sweep
const int PIN_R = 18;
const int PIN_G = 19;
const int PIN_B = 21;
const int SERVO_PIN = 5;

void setup() {
    Serial.begin(115200);
    pinMode(PIN_R, OUTPUT);
    pinMode(PIN_G, OUTPUT);
    pinMode(PIN_B, OUTPUT);
    pinMode(SERVO_PIN, OUTPUT);
    Serial.println("Starting RGB PWM + Servo Demo");
}

void loop() {
    analogWrite(PIN_R, 255);
    analogWrite(PIN_G, 40);
    analogWrite(PIN_B, 0);
    analogWrite(SERVO_PIN, 45);
    Serial.println("Color: Amber | Servo: 45 deg");
    delay(450);

    analogWrite(PIN_R, 0);
    analogWrite(PIN_G, 220);
    analogWrite(PIN_B, 180);
    analogWrite(SERVO_PIN, 135);
    Serial.println("Color: Cyan  | Servo: 135 deg");
    delay(450);

    analogWrite(PIN_R, 180);
    analogWrite(PIN_G, 0);
    analogWrite(PIN_B, 255);
    analogWrite(SERVO_PIN, 220);
    Serial.println("Color: Violet | Servo: 220");
    delay(450);
}
"#
        .to_string();
        proj
    }

    pub fn save_to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated);

            let manifest_json = serde_json::to_vec_pretty(&self.manifest)?;
            zip.start_file("manifest.json", options)?;
            zip.write_all(&manifest_json)?;

            let scene_json = serde_json::to_vec_pretty(&self.scene)?;
            zip.start_file("scene.json", options)?;
            zip.write_all(&scene_json)?;

            let code_path = format!("code/{}", self.code.filename);
            zip.start_file(code_path, options)?;
            zip.write_all(self.code.source.as_bytes())?;

            zip.finish()?;
        }
        Ok(cursor.into_inner())
    }

    pub fn load_from_bytes(bytes: &[u8]) -> Result<Self> {
        let cursor = Cursor::new(bytes);
        let mut archive = ZipArchive::new(cursor)?;

        let manifest: ProjectManifest = {
            let mut file = archive
                .by_name("manifest.json")
                .map_err(|_| TpcbError::InvalidArchive("manifest.json fehlt".to_string()))?;
            let mut buf = Vec::new();
            file.read_to_end(&mut buf)?;
            serde_json::from_slice(&buf)?
        };

        let scene: SceneState = {
            let mut file = archive
                .by_name("scene.json")
                .map_err(|_| TpcbError::InvalidArchive("scene.json fehlt".to_string()))?;
            let mut buf = Vec::new();
            file.read_to_end(&mut buf)?;
            serde_json::from_slice(&buf)?
        };

        let mut loaded_code: Option<CodeFile> = None;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let name = file.name()?.into_owned();
            if let Some(stripped) = name.strip_prefix("code/")
                && !stripped.is_empty()
            {
                let mut source = String::new();
                file.read_to_string(&mut source)?;
                loaded_code = Some(CodeFile {
                    filename: stripped.to_string(),
                    language: CodeLanguage::from_filename(stripped),
                    source,
                });
                break;
            }
        }

        Ok(Self {
            manifest,
            scene,
            code: loaded_code.unwrap_or_default(),
        })
    }

    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<()> {
        let bytes = self.save_to_bytes()?;
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
        Ok(())
    }

    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        Self::load_from_bytes(&bytes)
    }

    pub fn export_bom_csv(&self, registry: &AssetRegistry) -> String {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for comp in &self.scene.components {
            *counts.entry(comp.comp_id.clone()).or_insert(0) += 1;
        }
        let mut csv = String::from("Part ID,Name,Category,Quantity\n");
        if let Some(board) = registry.board(&self.scene.board_id) {
            csv.push_str(&format!(
                "{},\"{}\",Microcontroller,1\n",
                board.id, board.name
            ));
        }
        for (comp_id, qty) in counts {
            if let Some(def) = registry.component(&comp_id) {
                csv.push_str(&format!(
                    "{},\"{}\",{},{}\n",
                    def.id,
                    def.name,
                    def.category.display_name(),
                    qty
                ));
            } else {
                csv.push_str(&format!("{comp_id},\"{comp_id}\",Unknown,{qty}\n"));
            }
        }
        csv
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinUsageStatus {
    Free,
    Used(usize),
    Power,
    Ground,
    Conflict(String),
}

#[derive(Debug, Clone)]
pub struct PinAnalysis {
    pub board_pins: HashMap<u32, PinUsageStatus>,
    pub conflicts: Vec<String>,
}

pub fn analyze_pins(project: &Project, registry: &AssetRegistry) -> PinAnalysis {
    let mut board_pins = HashMap::new();
    let mut conflicts = Vec::new();

    let Some(board) = registry.board(&project.scene.board_id) else {
        return PinAnalysis {
            board_pins,
            conflicts,
        };
    };

    // Count wires per board pin & detect direct Power <-> Ground shorts
    let mut wire_counts: HashMap<u32, usize> = HashMap::new();
    let mut adj: HashMap<WireEndpoint, Vec<WireEndpoint>> = HashMap::new();

    for wire in &project.scene.wires {
        adj.entry(wire.from.clone())
            .or_default()
            .push(wire.to.clone());
        adj.entry(wire.to.clone())
            .or_default()
            .push(wire.from.clone());

        if let WireEndpoint::BoardPin { pin_id } = wire.from {
            *wire_counts.entry(pin_id).or_insert(0) += 1;
        }
        if let WireEndpoint::BoardPin { pin_id } = wire.to {
            *wire_counts.entry(pin_id).or_insert(0) += 1;
        }
    }
    for trace in &project.scene.traces {
        let a = WireEndpoint::PerfboardHole {
            hx: trace.from_hx,
            hz: trace.from_hz,
        };
        let b = WireEndpoint::PerfboardHole {
            hx: trace.to_hx,
            hz: trace.to_hz,
        };
        adj.entry(a.clone()).or_default().push(b.clone());
        adj.entry(b).or_default().push(a);
    }
    for comp in &project.scene.components {
        if let Some(def) = registry.component(&comp.comp_id) {
            for pin in &def.pins {
                if let Some(anchor) = def.pin_anchor(pin)
                    && anchor.pos[1] < 0.0015
                {
                    let wp = comp.world_pin_pos(anchor.position());
                    let hx = (wp.x / 0.00254).round() as i32;
                    let hz = (wp.z / 0.00254).round() as i32;
                    let hole_ep = WireEndpoint::PerfboardHole { hx, hz };
                    let pin_ep = WireEndpoint::ComponentPin {
                        instance_id: comp.instance_id,
                        pin_id: pin.id.clone(),
                    };
                    adj.entry(pin_ep.clone()).or_default().push(hole_ep.clone());
                    adj.entry(hole_ep).or_default().push(pin_ep);
                }
            }
        }
    }

    // Connected components traversal to detect electrical conflicts on nets
    let mut visited: HashSet<WireEndpoint> = HashSet::new();
    let mut conflict_pins: HashMap<u32, String> = HashMap::new();

    for ep in adj.keys() {
        if visited.contains(ep) {
            continue;
        }
        let mut queue = vec![ep.clone()];
        let mut net = Vec::new();
        visited.insert(ep.clone());
        while let Some(curr) = queue.pop() {
            net.push(curr.clone());
            if let Some(neighbors) = adj.get(&curr) {
                for n in neighbors {
                    if visited.insert(n.clone()) {
                        queue.push(n.clone());
                    }
                }
            }
        }

        let mut has_power = false;
        let mut has_ground = false;
        let mut gpio_pins_in_net = Vec::new();
        let mut has_anode_and_cathode_same_net = false;
        let mut comp_roles: HashMap<u64, Vec<PinRole>> = HashMap::new();

        for node in &net {
            match node {
                WireEndpoint::BoardPin { pin_id } => {
                    if let Some(bp) = board.find_pin(*pin_id) {
                        match bp.kind {
                            PinKind::Power => has_power = true,
                            PinKind::Ground => has_ground = true,
                            PinKind::Gpio | PinKind::Adc | PinKind::InputOnly => {
                                gpio_pins_in_net.push(bp);
                            }
                        }
                    }
                }
                WireEndpoint::ComponentPin {
                    instance_id,
                    pin_id,
                } => {
                    if let Some(inst) = project
                        .scene
                        .components
                        .iter()
                        .find(|c| c.instance_id == *instance_id)
                        && let Some(def) = registry.component(&inst.comp_id)
                        && let Some(cp) = def.find_pin(pin_id)
                    {
                        comp_roles.entry(*instance_id).or_default().push(cp.role);
                    }
                }
                WireEndpoint::PerfboardHole { .. } => {}
            }
        }

        for roles in comp_roles.values() {
            if roles.contains(&PinRole::Anode) && roles.contains(&PinRole::Cathode) {
                has_anode_and_cathode_same_net = true;
            }
        }

        if has_power && has_ground {
            let msg = "Kurzschluss: Versorgungsspannung (3V3/VIN) direkt mit GND verbunden!".to_string();
            conflicts.push(msg.clone());
            for node in &net {
                if let WireEndpoint::BoardPin { pin_id } = node {
                    conflict_pins.insert(*pin_id, msg.clone());
                }
            }
        }

        if gpio_pins_in_net.len() > 1 {
            let names: Vec<_> = gpio_pins_in_net.iter().map(|p| p.name.as_str()).collect();
            let msg = format!(
                "Multi-Pin-Konflikt: Mehrere MCU-Pins direkt verbunden ({})",
                names.join(", ")
            );
            conflicts.push(msg.clone());
            for bp in &gpio_pins_in_net {
                conflict_pins.insert(bp.id, msg.clone());
            }
        }

        if has_anode_and_cathode_same_net {
            let msg = "Bauteil-Konflikt: Anode und Kathode derselben LED liegen am selben Knoten".to_string();
            conflicts.push(msg.clone());
            for bp in &gpio_pins_in_net {
                conflict_pins.insert(bp.id, msg.clone());
            }
        }
    }

    for pin in &board.pins {
        if let Some(reason) = conflict_pins.get(&pin.id) {
            board_pins.insert(pin.id, PinUsageStatus::Conflict(reason.clone()));
            continue;
        }
        let count = wire_counts.get(&pin.id).copied().unwrap_or(0);
        let status = match pin.kind {
            PinKind::Power if count == 0 => PinUsageStatus::Power,
            PinKind::Ground if count == 0 => PinUsageStatus::Ground,
            _ if count > 0 => PinUsageStatus::Used(count),
            _ => PinUsageStatus::Free,
        };
        board_pins.insert(pin.id, status);
    }

    PinAnalysis {
        board_pins,
        conflicts,
    }
}

use std::collections::BTreeMap;
use std::path::Path;
use tracing::info;

use crate::board::{Anchor, BoardDef, BoardPin, BusDef, PinKind, PowerSpec};
use crate::component::{ComponentCategory, ComponentDef, ComponentPin, PinRole, SimSpec, SimType};
use crate::error::Result;
use crate::glb_gen;

#[derive(Debug, Clone, Default)]
pub struct AssetRegistry {
    pub boards: BTreeMap<String, BoardDef>,
    pub board_models: BTreeMap<String, Vec<u8>>,
    pub components: BTreeMap<String, ComponentDef>,
    pub component_models: BTreeMap<String, Vec<u8>>,
}

impl AssetRegistry {
    pub fn load_or_init(assets_dir: impl AsRef<Path>) -> Result<Self> {
        let dir = assets_dir.as_ref();
        ensure_default_assets(dir)?;

        let mut reg = Self::default();
        let boards_dir = dir.join("boards");
        if boards_dir.exists() {
            for entry in std::fs::read_dir(&boards_dir)? {
                let entry = entry?;
                if !entry.file_type()?.is_dir() {
                    continue;
                }
                let json_path = entry.path().join("board.json");
                if json_path.exists() {
                    let data = std::fs::read(&json_path)?;
                    let def: BoardDef = serde_json::from_slice(&data)?;
                    let glb_path = entry.path().join(&def.model);
                    if glb_path.exists() {
                        reg.board_models
                            .insert(def.id.clone(), std::fs::read(&glb_path)?);
                    }
                    reg.boards.insert(def.id.clone(), def);
                }
            }
        }

        let comps_dir = dir.join("components");
        if comps_dir.exists() {
            for entry in std::fs::read_dir(&comps_dir)? {
                let entry = entry?;
                if !entry.file_type()?.is_dir() {
                    continue;
                }
                let json_path = entry.path().join("comp.json");
                if json_path.exists() {
                    let data = std::fs::read(&json_path)?;
                    let def: ComponentDef = serde_json::from_slice(&data)?;
                    let glb_path = entry.path().join(&def.model);
                    if glb_path.exists() {
                        reg.component_models
                            .insert(def.id.clone(), std::fs::read(&glb_path)?);
                    }
                    reg.components.insert(def.id.clone(), def);
                }
            }
        }

        info!(
            "Loaded {} boards and {} components from {}",
            reg.boards.len(),
            reg.components.len(),
            dir.display()
        );
        Ok(reg)
    }

    pub fn board(&self, id: &str) -> Option<&BoardDef> {
        self.boards.get(id)
    }

    pub fn component(&self, id: &str) -> Option<&ComponentDef> {
        self.components.get(id)
    }
}

pub fn ensure_default_assets(assets_dir: &Path) -> Result<()> {
    write_board_if_missing(
        &assets_dir.join("boards").join("esp32-devkit-v1"),
        &default_esp32_board(),
        glb_gen::build_esp32_glb,
    )?;
    write_board_if_missing(
        &assets_dir.join("boards").join("arduino-uno"),
        &default_arduino_uno_board(),
        glb_gen::build_arduino_uno_glb,
    )?;

    write_comp_if_missing(
        &assets_dir.join("components").join("led-red"),
        &default_led("led-red", "LED Red (5mm)", [1.0, 0.18, 0.15]),
        || glb_gen::build_led_glb([0.92, 0.14, 0.14, 1.0]),
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("led-green"),
        &default_led("led-green", "LED Green (5mm)", [0.16, 0.95, 0.32]),
        || glb_gen::build_led_glb([0.14, 0.85, 0.26, 1.0]),
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("led-blue"),
        &default_led("led-blue", "LED Blue (5mm)", [0.18, 0.48, 1.0]),
        || glb_gen::build_led_glb([0.16, 0.42, 0.95, 1.0]),
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("led-yellow"),
        &default_led("led-yellow", "LED Yellow (5mm)", [1.0, 0.85, 0.14]),
        || glb_gen::build_led_glb([0.95, 0.78, 0.12, 1.0]),
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("led-rgb"),
        &default_led_rgb(),
        glb_gen::build_rgb_led_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("button"),
        &default_button(),
        glb_gen::build_button_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("resistor-220"),
        &default_resistor(),
        glb_gen::build_resistor_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("oled-ssd1306"),
        &default_oled(),
        glb_gen::build_oled_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("servo-sg90"),
        &default_servo(),
        glb_gen::build_servo_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("potentiometer-10k"),
        &default_potentiometer(),
        glb_gen::build_potentiometer_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("buzzer-piezo"),
        &default_buzzer(),
        glb_gen::build_buzzer_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("dht22"),
        &default_dht22(),
        glb_gen::build_dht22_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("hcsr04"),
        &default_hcsr04(),
        glb_gen::build_hcsr04_glb,
    )?;
    write_comp_if_missing(
        &assets_dir.join("components").join("relay-5v"),
        &default_relay(),
        glb_gen::build_relay_glb,
    )?;

    Ok(())
}

fn write_board_if_missing(
    folder: &Path,
    def: &BoardDef,
    glb_fn: impl FnOnce() -> Vec<u8>,
) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let json_path = folder.join("board.json");
    if !json_path.exists() {
        std::fs::write(&json_path, serde_json::to_vec_pretty(def)?)?;
    }
    let glb_path = folder.join(&def.model);
    if !glb_path.exists() {
        std::fs::write(&glb_path, glb_fn())?;
    }
    Ok(())
}

fn write_comp_if_missing(
    folder: &Path,
    def: &ComponentDef,
    glb_fn: impl FnOnce() -> Vec<u8>,
) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let json_path = folder.join("comp.json");
    if !json_path.exists() {
        std::fs::write(&json_path, serde_json::to_vec_pretty(def)?)?;
    }
    let glb_path = folder.join(&def.model);
    if !glb_path.exists() {
        std::fs::write(&glb_path, glb_fn())?;
    }
    Ok(())
}

type PinRow = (
    u32,
    &'static str,
    PinKind,
    &'static [&'static str],
    Option<&'static str>,
    Option<f32>,
);

fn default_esp32_board() -> BoardDef {
    // 15 pins left (x = -0.0127), 15 pins right (x = +0.0127), 2.54mm pitch
    let left_defs: [PinRow; 15] = [
        (100, "3V3", PinKind::Power, &["3.3V_OUT"], None, Some(3.3)),
        (36, "GPIO36", PinKind::InputOnly, &["ADC1_CH0", "VP"], None, None),
        (39, "GPIO39", PinKind::InputOnly, &["ADC1_CH3", "VN"], None, None),
        (34, "GPIO34", PinKind::InputOnly, &["ADC1_CH6"], None, None),
        (35, "GPIO35", PinKind::InputOnly, &["ADC1_CH7"], None, None),
        (32, "GPIO32", PinKind::Gpio, &["GPIO", "ADC1_CH4", "PWM"], None, None),
        (33, "GPIO33", PinKind::Gpio, &["GPIO", "ADC1_CH5", "PWM"], None, None),
        (25, "GPIO25", PinKind::Gpio, &["GPIO", "DAC1"], None, None),
        (26, "GPIO26", PinKind::Gpio, &["GPIO", "DAC2"], None, None),
        (27, "GPIO27", PinKind::Gpio, &["GPIO", "ADC2_CH7"], None, None),
        (14, "GPIO14", PinKind::Gpio, &["GPIO", "HSPI_CLK"], None, None),
        (12, "GPIO12", PinKind::Gpio, &["GPIO", "HSPI_MISO"], None, None),
        (13, "GPIO13", PinKind::Gpio, &["GPIO", "HSPI_MOSI"], None, None),
        (103, "GND_L", PinKind::Ground, &["GND"], None, Some(0.0)),
        (101, "VIN", PinKind::Power, &["5V_VIN"], None, Some(5.0)),
    ];

    let right_defs: [PinRow; 15] = [
        (102, "GND", PinKind::Ground, &["GND"], None, Some(0.0)),
        (23, "GPIO23", PinKind::Gpio, &["GPIO", "VSPI_MOSI"], Some("SPI0_MOSI"), None),
        (22, "GPIO22", PinKind::Gpio, &["GPIO", "I2C_SCL"], Some("I2C0_SCL"), None),
        (1, "GPIO1", PinKind::Gpio, &["GPIO", "UART0_TX"], Some("UART0_TX"), None),
        (3, "GPIO3", PinKind::Gpio, &["GPIO", "UART0_RX"], Some("UART0_RX"), None),
        (21, "GPIO21", PinKind::Gpio, &["GPIO", "I2C_SDA"], Some("I2C0_SDA"), None),
        (19, "GPIO19", PinKind::Gpio, &["GPIO", "VSPI_MISO", "PWM"], Some("SPI0_MISO"), None),
        (18, "GPIO18", PinKind::Gpio, &["GPIO", "VSPI_SCK", "PWM"], Some("SPI0_SCK"), None),
        (5, "GPIO5", PinKind::Gpio, &["GPIO", "VSPI_CS", "PWM"], Some("SPI0_CS"), None),
        (17, "GPIO17", PinKind::Gpio, &["GPIO", "UART2_TX"], None, None),
        (16, "GPIO16", PinKind::Gpio, &["GPIO", "UART2_RX"], None, None),
        (4, "GPIO4", PinKind::Gpio, &["GPIO", "ADC2_CH0", "TOUCH0"], None, None),
        (0, "GPIO0", PinKind::Gpio, &["GPIO", "BOOT", "ADC2_CH1"], None, None),
        (2, "GPIO2", PinKind::Gpio, &["GPIO", "LED_BUILTIN", "ADC2_CH2"], None, None),
        (15, "GPIO15", PinKind::Gpio, &["GPIO", "ADC2_CH3", "PWM"], None, None),
    ];

    let mut pins = Vec::new();
    let mut anchors = BTreeMap::new();

    for (idx, (id, name, kind, funcs, bus, voltage)) in left_defs.into_iter().enumerate() {
        let z = ((idx as i32) - 7) as f32 * 0.00254;
        let anchor_key = name.to_lowercase();
        anchors.insert(
            anchor_key.clone(),
            Anchor {
                pos: [-0.0127, 0.0058, z],
                normal: [0.0, 1.0, 0.0],
            },
        );
        pins.push(BoardPin {
            id,
            name: name.to_string(),
            kind,
            anchor: Some(anchor_key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(str::to_string),
            voltage,
        });
    }

    for (idx, (id, name, kind, funcs, bus, voltage)) in right_defs.into_iter().enumerate() {
        let z = ((idx as i32) - 7) as f32 * 0.00254;
        let anchor_key = name.to_lowercase();
        anchors.insert(
            anchor_key.clone(),
            Anchor {
                pos: [0.0127, 0.0058, z],
                normal: [0.0, 1.0, 0.0],
            },
        );
        pins.push(BoardPin {
            id,
            name: name.to_string(),
            kind,
            anchor: Some(anchor_key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(str::to_string),
            voltage,
        });
    }

    BoardDef {
        id: "esp32-devkit-v1".to_string(),
        name: "ESP32 DevKit V1".to_string(),
        vendor: "Espressif".to_string(),
        model: "model.glb".to_string(),
        pins,
        buses: vec![
            BusDef {
                name: "I2C0".to_string(),
                protocol: "i2c".to_string(),
                pins: BTreeMap::from([("sda".to_string(), 21), ("scl".to_string(), 22)]),
            },
            BusDef {
                name: "SPI0".to_string(),
                protocol: "spi".to_string(),
                pins: BTreeMap::from([
                    ("mosi".to_string(), 23),
                    ("miso".to_string(), 19),
                    ("sck".to_string(), 18),
                    ("cs".to_string(), 5),
                ]),
            },
        ],
        power: PowerSpec {
            logic_v: 3.3,
            vin: 5.0,
            max_ma: 500,
        },
        anchors,
    }
}

fn default_arduino_uno_board() -> BoardDef {
    let mut pins = Vec::new();
    let mut anchors = BTreeMap::new();

    // Power & Analog on left header (x = -0.024)
    let left: [(u32, &str, PinKind, Option<f32>); 9] = [
        (100, "3V3", PinKind::Power, Some(3.3)),
        (101, "5V", PinKind::Power, Some(5.0)),
        (102, "GND", PinKind::Ground, Some(0.0)),
        (103, "GND2", PinKind::Ground, Some(0.0)),
        (14, "A0", PinKind::Adc, None),
        (15, "A1", PinKind::Adc, None),
        (16, "A2", PinKind::Adc, None),
        (17, "A3", PinKind::Adc, None),
        (18, "A4", PinKind::Gpio, None),
    ];

    for (idx, (id, name, kind, voltage)) in left.into_iter().enumerate() {
        let z = -0.014 + (idx as f32) * 0.0038;
        let key = name.to_lowercase();
        anchors.insert(
            key.clone(),
            Anchor {
                pos: [-0.024, 0.0078, z],
                normal: [0.0, 1.0, 0.0],
            },
        );
        pins.push(BoardPin {
            id,
            name: name.to_string(),
            kind,
            anchor: Some(key),
            functions: vec![name.to_string()],
            bus: None,
            voltage,
        });
    }

    // Digital D0..D13 on right header (x = +0.024)
    for d in 0..=13u32 {
        let z = 0.022 - (d as f32) * 0.0028;
        let name = format!("D{d}");
        let key = name.to_lowercase();
        anchors.insert(
            key.clone(),
            Anchor {
                pos: [0.024, 0.0078, z],
                normal: [0.0, 1.0, 0.0],
            },
        );
        let mut funcs = vec!["GPIO".to_string()];
        if matches!(d, 3 | 5 | 6 | 9 | 10 | 11) {
            funcs.push("PWM".to_string());
        }
        if d == 13 {
            funcs.push("LED_BUILTIN".to_string());
        }
        pins.push(BoardPin {
            id: d,
            name,
            kind: PinKind::Gpio,
            anchor: Some(key),
            functions: funcs,
            bus: None,
            voltage: None,
        });
    }

    BoardDef {
        id: "arduino-uno".to_string(),
        name: "Arduino Uno R3".to_string(),
        vendor: "Arduino".to_string(),
        model: "model.glb".to_string(),
        pins,
        buses: vec![],
        power: PowerSpec {
            logic_v: 5.0,
            vin: 5.0,
            max_ma: 500,
        },
        anchors,
    }
}

fn default_led(id: &str, name: &str, color: [f32; 3]) -> ComponentDef {
    ComponentDef {
        id: id.to_string(),
        name: name.to_string(),
        category: ComponentCategory::Led,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin {
                id: "anode".to_string(),
                name: "Anode (+)".to_string(),
                role: PinRole::Anode,
                anchor: Some("anode".to_string()),
            },
            ComponentPin {
                id: "cathode".to_string(),
                name: "Cathode (-)".to_string(),
                role: PinRole::Cathode,
                anchor: Some("cathode".to_string()),
            },
        ],
        sim: SimSpec {
            kind: SimType::Led,
            forward_voltage: 2.0,
            forward_current_ma: 20.0,
            color,
            glow_intensity: 1.0,
            resistance_ohm: None,
        },
        // Exact 2.54mm perfboard hole centers: Anode at (0, 0), Cathode at (+2.54mm, 0)
        anchors: BTreeMap::from([
            (
                "anode".to_string(),
                Anchor {
                    pos: [0.0, 0.0004, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
            ),
            (
                "cathode".to_string(),
                Anchor {
                    pos: [0.00254, 0.0004, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
            ),
        ]),
    }
}

fn default_led_rgb() -> ComponentDef {
    ComponentDef {
        id: "led-rgb".to_string(),
        name: "LED RGB (Common Cathode)".to_string(),
        category: ComponentCategory::Led,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin {
                id: "r".to_string(),
                name: "Red".to_string(),
                role: PinRole::Red,
                anchor: Some("r".to_string()),
            },
            ComponentPin {
                id: "cathode".to_string(),
                name: "Common (-)".to_string(),
                role: PinRole::Cathode,
                anchor: Some("cathode".to_string()),
            },
            ComponentPin {
                id: "g".to_string(),
                name: "Green".to_string(),
                role: PinRole::Green,
                anchor: Some("g".to_string()),
            },
            ComponentPin {
                id: "b".to_string(),
                name: "Blue".to_string(),
                role: PinRole::Blue,
                anchor: Some("b".to_string()),
            },
        ],
        sim: SimSpec {
            kind: SimType::RgbLed,
            forward_voltage: 2.1,
            forward_current_ma: 20.0,
            color: [1.0, 1.0, 1.0],
            glow_intensity: 1.0,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("r".to_string(), Anchor { pos: [-0.00254, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("cathode".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("g".to_string(), Anchor { pos: [0.00254, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("b".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_button() -> ComponentDef {
    ComponentDef {
        id: "button".to_string(),
        name: "Tactile Button (6mm)".to_string(),
        category: ComponentCategory::Switch,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin {
                id: "a".to_string(),
                name: "Pin A".to_string(),
                role: PinRole::TerminalA,
                anchor: Some("a".to_string()),
            },
            ComponentPin {
                id: "b".to_string(),
                name: "Pin B".to_string(),
                role: PinRole::TerminalB,
                anchor: Some("b".to_string()),
            },
        ],
        sim: SimSpec {
            kind: SimType::Button,
            forward_voltage: 0.0,
            forward_current_ma: 0.0,
            color: [0.88, 0.22, 0.20],
            glow_intensity: 0.0,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("a".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("b".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_resistor() -> ComponentDef {
    ComponentDef {
        id: "resistor-220".to_string(),
        name: "Resistor 220 Ohm".to_string(),
        category: ComponentCategory::Passive,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin {
                id: "p1".to_string(),
                name: "Lead 1".to_string(),
                role: PinRole::TerminalA,
                anchor: Some("p1".to_string()),
            },
            ComponentPin {
                id: "p2".to_string(),
                name: "Lead 2".to_string(),
                role: PinRole::TerminalB,
                anchor: Some("p2".to_string()),
            },
        ],
        sim: SimSpec {
            kind: SimType::Resistor,
            forward_voltage: 0.0,
            forward_current_ma: 0.0,
            color: [0.85, 0.74, 0.54],
            glow_intensity: 0.0,
            resistance_ohm: Some(220.0),
        },
        anchors: BTreeMap::from([
            ("p1".to_string(), Anchor { pos: [-0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("p2".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_oled() -> ComponentDef {
    ComponentDef {
        id: "oled-ssd1306".to_string(),
        name: "OLED 0.96\" SSD1306 (I2C)".to_string(),
        category: ComponentCategory::Display,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "scl".to_string(), name: "SCL".to_string(), role: PinRole::Scl, anchor: Some("scl".to_string()) },
            ComponentPin { id: "sda".to_string(), name: "SDA".to_string(), role: PinRole::Sda, anchor: Some("sda".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Display,
            forward_voltage: 3.3,
            forward_current_ma: 15.0,
            color: [0.20, 0.80, 1.0],
            glow_intensity: 0.8,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("gnd".to_string(), Anchor { pos: [-0.00254, 0.0046, -0.01016], normal: [0.0, 1.0, 0.0] }),
            ("vcc".to_string(), Anchor { pos: [0.0, 0.0046, -0.01016], normal: [0.0, 1.0, 0.0] }),
            ("scl".to_string(), Anchor { pos: [0.00254, 0.0046, -0.01016], normal: [0.0, 1.0, 0.0] }),
            ("sda".to_string(), Anchor { pos: [0.00508, 0.0046, -0.01016], normal: [0.0, 1.0, 0.0] }),
        ]),
    }
}

fn default_servo() -> ComponentDef {
    ComponentDef {
        id: "servo-sg90".to_string(),
        name: "Micro Servo SG90".to_string(),
        category: ComponentCategory::Actuator,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "pwm".to_string(), name: "PWM".to_string(), role: PinRole::Signal, anchor: Some("pwm".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Servo,
            forward_voltage: 5.0,
            forward_current_ma: 120.0,
            color: [0.95, 0.65, 0.15],
            glow_intensity: 0.4,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("gnd".to_string(), Anchor { pos: [-0.00254, 0.0036, 0.00762], normal: [0.0, 1.0, 0.0] }),
            ("vcc".to_string(), Anchor { pos: [0.0, 0.0036, 0.00762], normal: [0.0, 1.0, 0.0] }),
            ("pwm".to_string(), Anchor { pos: [0.00254, 0.0036, 0.00762], normal: [0.0, 1.0, 0.0] }),
        ]),
    }
}

fn default_potentiometer() -> ComponentDef {
    ComponentDef {
        id: "potentiometer-10k".to_string(),
        name: "Potentiometer 10k Ohm".to_string(),
        category: ComponentCategory::Passive,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "wiper".to_string(), name: "OUT".to_string(), role: PinRole::Signal, anchor: Some("wiper".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Sensor,
            forward_voltage: 0.0,
            forward_current_ma: 1.0,
            color: [0.15, 0.45, 0.85],
            glow_intensity: 0.0,
            resistance_ohm: Some(10_000.0),
        },
        anchors: BTreeMap::from([
            ("vcc".to_string(), Anchor { pos: [-0.00254, 0.0004, 0.00508], normal: [0.0, 0.0, 1.0] }),
            ("wiper".to_string(), Anchor { pos: [0.0, 0.0004, 0.00508], normal: [0.0, 0.0, 1.0] }),
            ("gnd".to_string(), Anchor { pos: [0.00254, 0.0004, 0.00508], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_buzzer() -> ComponentDef {
    ComponentDef {
        id: "buzzer-piezo".to_string(),
        name: "Piezo Buzzer (5V)".to_string(),
        category: ComponentCategory::Actuator,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin { id: "anode".to_string(), name: "+".to_string(), role: PinRole::Anode, anchor: Some("anode".to_string()) },
            ComponentPin { id: "cathode".to_string(), name: "-".to_string(), role: PinRole::Cathode, anchor: Some("cathode".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Led,
            forward_voltage: 3.0,
            forward_current_ma: 15.0,
            color: [0.95, 0.72, 0.18],
            glow_intensity: 0.6,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("anode".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("cathode".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_dht22() -> ComponentDef {
    ComponentDef {
        id: "dht22".to_string(),
        name: "DHT22 Temp/Humidity".to_string(),
        category: ComponentCategory::Sensor,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "data".to_string(), name: "DATA".to_string(), role: PinRole::Signal, anchor: Some("data".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Sensor,
            forward_voltage: 3.3,
            forward_current_ma: 2.0,
            color: [0.92, 0.94, 0.96],
            glow_intensity: 0.2,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("vcc".to_string(), Anchor { pos: [-0.00254, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("data".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("gnd".to_string(), Anchor { pos: [0.00254, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_hcsr04() -> ComponentDef {
    ComponentDef {
        id: "hcsr04".to_string(),
        name: "HC-SR04 Ultrasonic".to_string(),
        category: ComponentCategory::Sensor,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "trig".to_string(), name: "TRIG".to_string(), role: PinRole::Signal, anchor: Some("trig".to_string()) },
            ComponentPin { id: "echo".to_string(), name: "ECHO".to_string(), role: PinRole::Signal, anchor: Some("echo".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Sensor,
            forward_voltage: 5.0,
            forward_current_ma: 15.0,
            color: [0.10, 0.42, 0.84],
            glow_intensity: 0.3,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("vcc".to_string(), Anchor { pos: [-0.00254, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("trig".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("echo".to_string(), Anchor { pos: [0.00254, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("gnd".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_relay() -> ComponentDef {
    ComponentDef {
        id: "relay-5v".to_string(),
        name: "Relay Module 5V".to_string(),
        category: ComponentCategory::Actuator,
        model: "model.glb".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
            ComponentPin { id: "in".to_string(), name: "IN".to_string(), role: PinRole::Signal, anchor: Some("in".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Relay,
            forward_voltage: 5.0,
            forward_current_ma: 70.0,
            color: [0.08, 0.50, 0.90],
            glow_intensity: 0.5,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("vcc".to_string(), Anchor { pos: [-0.00254, 0.0038, 0.0127], normal: [0.0, 1.0, 0.0] }),
            ("gnd".to_string(), Anchor { pos: [0.0, 0.0038, 0.0127], normal: [0.0, 1.0, 0.0] }),
            ("in".to_string(), Anchor { pos: [0.00254, 0.0038, 0.0127], normal: [0.0, 1.0, 0.0] }),
        ]),
    }
}

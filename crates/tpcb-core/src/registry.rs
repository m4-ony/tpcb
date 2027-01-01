use std::collections::BTreeMap;
use std::path::Path;
use tracing::info;

use crate::board::{Anchor, BoardDef, BoardPin, BusDef, PinKind, PowerSpec};
use crate::component::{ComponentCategory, ComponentDef, ComponentPin, PinRole, SimSpec, SimType};
use crate::error::Result;

#[derive(Debug, Clone, Default)]
pub struct AssetRegistry {
    pub boards: BTreeMap<String, BoardDef>,
    pub components: BTreeMap<String, ComponentDef>,
    pub board_glb_overrides: BTreeMap<String, Vec<u8>>,
    pub comp_glb_overrides: BTreeMap<String, Vec<u8>>,
}

impl AssetRegistry {
    /// Loads declarative JSON definitions + any optional user-provided `.glb` overrides.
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
                let folder = entry.path();
                let json_path = folder.join("board.json");
                if json_path.exists() {
                    let data = std::fs::read(&json_path)?;
                    let def: BoardDef = serde_json::from_slice(&data)?;
                    if let Some(glb_bytes) = find_optional_glb(&folder, &def.model) {
                        reg.board_glb_overrides.insert(def.id.clone(), glb_bytes);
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
                let folder = entry.path();
                let json_path = folder.join("comp.json");
                if json_path.exists() {
                    let data = std::fs::read(&json_path)?;
                    let def: ComponentDef = serde_json::from_slice(&data)?;
                    if let Some(glb_bytes) = find_optional_glb(&folder, &def.model) {
                        reg.comp_glb_overrides.insert(def.id.clone(), glb_bytes);
                    }
                    reg.components.insert(def.id.clone(), def);
                }
            }
        }

        info!(
            "Loaded {} boards ({} custom .glb) and {} components ({} custom .glb)",
            reg.boards.len(),
            reg.board_glb_overrides.len(),
            reg.components.len(),
            reg.comp_glb_overrides.len(),
        );
        Ok(reg)
    }

    pub fn install_board_glb(
        &mut self,
        assets_dir: &Path,
        board_id: &str,
        glb_bytes: Vec<u8>,
    ) -> Result<()> {
        let folder = assets_dir.join("boards").join(board_id);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("model.glb"), &glb_bytes)?;
        if let Some(def) = self.boards.get_mut(board_id) {
            def.model = "model.glb".to_string();
            std::fs::write(folder.join("board.json"), serde_json::to_vec_pretty(def)?)?;
        }
        self.board_glb_overrides.insert(board_id.to_string(), glb_bytes);
        Ok(())
    }

    pub fn board(&self, id: &str) -> Option<&BoardDef> {
        self.boards.get(id)
    }

    pub fn component(&self, id: &str) -> Option<&ComponentDef> {
        self.components.get(id)
    }
}

pub fn ensure_default_assets(assets_dir: &Path) -> Result<()> {
    for board in [
        default_esp32_board(),
        default_arduino_uno_board(),
        default_arduino_nano_board(),
        default_rp2040_pico_board(),
        default_rp2040_zero_board(),
        default_stm32_bluepill_board(),
    ] {
        write_board_json(&assets_dir.join("boards").join(&board.id), &board)?;
    }

    for comp in [
        default_led("led-red", "LED Red (5mm)", [1.0, 0.18, 0.15]),
        default_led("led-green", "LED Green (5mm)", [0.16, 0.95, 0.32]),
        default_led("led-blue", "LED Blue (5mm)", [0.18, 0.48, 1.0]),
        default_led("led-yellow", "LED Yellow (5mm)", [1.0, 0.85, 0.14]),
        default_led_rgb(),
        default_button(),
        default_joystick(),
        default_resistor(),
        default_oled(),
        default_servo(),
        default_potentiometer(),
        default_buzzer(),
        default_dht22(),
        default_hcsr04(),
        default_relay(),
        default_sensor("bme280", "BME280 Temp/Hum/Press", [0.42, 0.16, 0.62], 3.3, 1.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("scl", "SCL", PinRole::Scl, [0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("sda", "SDA", PinRole::Sda, [0.00508, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("bmp280", "BMP280 Barometer", [0.24, 0.22, 0.68], 3.3, 1.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("scl", "SCL", PinRole::Scl, [0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("sda", "SDA", PinRole::Sda, [0.00508, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("ds18b20", "DS18B20 Temp Probe", [0.16, 0.17, 0.20], 3.3, 1.5, &[
            ("gnd", "GND", PinRole::Gnd, [-0.00254, 0.0004, 0.0], [0.0, 0.0, 1.0]),
            ("dq", "DQ", PinRole::Signal, [0.0, 0.0004, 0.0], [0.0, 0.0, 1.0]),
            ("vdd", "VDD", PinRole::Vcc, [0.00254, 0.0004, 0.0], [0.0, 0.0, 1.0]),
        ]),
        default_sensor("pir-hcsr501", "PIR HC-SR501 Motion", [0.14, 0.56, 0.24], 5.0, 65.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("out", "OUT", PinRole::Signal, [0.0, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("mpu6050", "MPU6050 IMU 6-Axis", [0.08, 0.30, 0.70], 3.3, 3.9, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00508, 0.0046, -0.00762], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [-0.00254, 0.0046, -0.00762], [0.0, 1.0, 0.0]),
            ("scl", "SCL", PinRole::Scl, [0.0, 0.0046, -0.00762], [0.0, 1.0, 0.0]),
            ("sda", "SDA", PinRole::Sda, [0.00254, 0.0046, -0.00762], [0.0, 1.0, 0.0]),
            ("int", "INT", PinRole::Signal, [0.00508, 0.0046, -0.00762], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("ldr-photoresistor", "LDR Photoresistor", [0.84, 0.58, 0.18], 3.3, 5.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("do", "DO", PinRole::Signal, [0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("ao", "AO", PinRole::Signal, [0.00508, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("bh1750", "BH1750 Lux Light", [0.10, 0.44, 0.78], 3.3, 0.2, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("scl", "SCL", PinRole::Scl, [0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("sda", "SDA", PinRole::Sda, [0.00508, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("vl53l0x", "VL53L0X ToF Laser", [0.50, 0.14, 0.56], 3.3, 19.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00508, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [-0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("scl", "SCL", PinRole::Scl, [0.0, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("sda", "SDA", PinRole::Sda, [0.00254, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
            ("xshut", "XSHUT", PinRole::Signal, [0.00508, 0.0046, -0.00508], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("mq2-gas", "MQ-2 Gas/Smoke", [0.62, 0.66, 0.72], 5.0, 150.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("do", "DO", PinRole::Signal, [0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("ao", "AO", PinRole::Signal, [0.00508, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("mq135-air", "MQ-135 Air Quality", [0.50, 0.58, 0.66], 5.0, 150.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("do", "DO", PinRole::Signal, [0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("ao", "AO", PinRole::Signal, [0.00508, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("sound-ky038", "KY-038 Sound Mic", [0.78, 0.16, 0.18], 5.0, 5.0, &[
            ("ao", "AO", PinRole::Signal, [-0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("vcc", "VCC", PinRole::Vcc, [0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("do", "DO", PinRole::Signal, [0.00508, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("ir-obstacle-fc51", "IR Obstacle FC-51", [0.12, 0.34, 0.74], 3.3, 20.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
            ("out", "OUT", PinRole::Signal, [0.00254, 0.0046, -0.01016], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("soil-moisture", "Soil Moisture Sensor", [0.18, 0.52, 0.34], 3.3, 15.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("do", "DO", PinRole::Signal, [0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("ao", "AO", PinRole::Signal, [0.00508, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("rain-drop", "Rain Drop Sensor", [0.12, 0.40, 0.68], 3.3, 15.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("do", "DO", PinRole::Signal, [0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("ao", "AO", PinRole::Signal, [0.00508, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
        ]),
        default_sensor("hall-a3144", "Hall Magnetic (A3144)", [0.22, 0.24, 0.28], 5.0, 9.0, &[
            ("vcc", "VCC", PinRole::Vcc, [-0.00254, 0.0004, 0.0], [0.0, 0.0, 1.0]),
            ("gnd", "GND", PinRole::Gnd, [0.0, 0.0004, 0.0], [0.0, 0.0, 1.0]),
            ("do", "DO", PinRole::Signal, [0.00254, 0.0004, 0.0], [0.0, 0.0, 1.0]),
        ]),
        default_sensor("ds3231-rtc", "DS3231 RTC Module", [0.10, 0.26, 0.64], 3.3, 1.5, &[
            ("gnd", "GND", PinRole::Gnd, [-0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("vcc", "VCC", PinRole::Vcc, [0.0, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("sda", "SDA", PinRole::Sda, [0.00254, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
            ("scl", "SCL", PinRole::Scl, [0.00508, 0.0046, -0.01270], [0.0, 1.0, 0.0]),
        ]),
    ] {
        write_comp_json(&assets_dir.join("components").join(&comp.id), &comp)?;
    }

    Ok(())
}

fn find_optional_glb(folder: &Path, model_field: &str) -> Option<Vec<u8>> {
    if model_field.ends_with(".glb") {
        let p = folder.join(model_field);
        if p.exists() {
            return std::fs::read(p).ok();
        }
    }
    let fallback = folder.join("model.glb");
    if fallback.exists() {
        return std::fs::read(fallback).ok();
    }
    None
}

fn write_board_json(folder: &Path, def: &BoardDef) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let json_path = folder.join("board.json");
    if !json_path.exists() {
        std::fs::write(&json_path, serde_json::to_vec_pretty(def)?)?;
    }
    Ok(())
}

fn write_comp_json(folder: &Path, def: &ComponentDef) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let json_path = folder.join("comp.json");
    if !json_path.exists() {
        std::fs::write(&json_path, serde_json::to_vec_pretty(def)?)?;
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

    build_dual_header_board(
        "esp32-devkit-v1",
        "ESP32 DevKit V1",
        "Espressif",
        0.0127,
        0.0058,
        &left_defs,
        &right_defs,
        vec![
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
        PowerSpec { logic_v: 3.3, vin: 5.0, max_ma: 500 },
    )
}

fn default_arduino_uno_board() -> BoardDef {
    let mut pins = Vec::new();
    let mut anchors = BTreeMap::new();

    // Left Power (3V3..VIN) + Analog (A0..A5) at exact 2.54mm pitch (x = -0.02413)
    let left_power: [(u32, &str, PinKind, f32, Option<f32>); 5] = [
        (100, "3V3", PinKind::Power, -0.00254, Some(3.3)),
        (101, "5V", PinKind::Power, 0.0, Some(5.0)),
        (102, "GND", PinKind::Ground, 0.00254, Some(0.0)),
        (103, "GND2", PinKind::Ground, 0.00508, Some(0.0)),
        (104, "VIN", PinKind::Power, 0.00762, Some(9.0)),
    ];
    for (id, name, kind, z, voltage) in left_power {
        let key = name.to_lowercase();
        anchors.insert(key.clone(), Anchor { pos: [-0.02413, 0.0102, z], normal: [0.0, 1.0, 0.0] });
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
    for i in 0..6u32 {
        let z = 0.01270 + (i as f32) * 0.00254;
        let name = format!("A{i}");
        let key = name.to_lowercase();
        anchors.insert(key.clone(), Anchor { pos: [-0.02413, 0.0102, z], normal: [0.0, 1.0, 0.0] });
        pins.push(BoardPin {
            id: 14 + i,
            name: name.clone(),
            kind: PinKind::Adc,
            anchor: Some(key),
            functions: vec![name, "GPIO".to_string()],
            bus: None,
            voltage: None,
        });
    }

    // Right Digital D13..D8 + D7..D0 at x = +0.02413
    for idx in 0..6u32 {
        let d = 13 - idx;
        let z = -0.00762 + (idx as f32) * 0.00254;
        let name = format!("D{d}");
        let key = name.to_lowercase();
        anchors.insert(key.clone(), Anchor { pos: [0.02413, 0.0102, z], normal: [0.0, 1.0, 0.0] });
        pins.push(BoardPin {
            id: d,
            name,
            kind: PinKind::Gpio,
            anchor: Some(key),
            functions: vec!["GPIO".to_string()],
            bus: None,
            voltage: None,
        });
    }
    for idx in 0..8u32 {
        let d = 7 - idx;
        let z = 0.01016 + (idx as f32) * 0.00254;
        let name = format!("D{d}");
        let key = name.to_lowercase();
        anchors.insert(key.clone(), Anchor { pos: [0.02413, 0.0102, z], normal: [0.0, 1.0, 0.0] });
        pins.push(BoardPin {
            id: d,
            name,
            kind: PinKind::Gpio,
            anchor: Some(key),
            functions: vec!["GPIO".to_string()],
            bus: None,
            voltage: None,
        });
    }

    BoardDef {
        id: "arduino-uno".to_string(),
        name: "Arduino Uno R3".to_string(),
        vendor: "Arduino".to_string(),
        model: "procedural".to_string(),
        pins,
        buses: vec![BusDef {
            name: "I2C0".to_string(),
            protocol: "i2c".to_string(),
            pins: BTreeMap::from([("sda".to_string(), 18), ("scl".to_string(), 19)]),
        }],
        power: PowerSpec { logic_v: 5.0, vin: 5.0, max_ma: 500 },
        anchors,
    }
}

fn default_arduino_nano_board() -> BoardDef {
    let left_defs: [PinRow; 15] = [
        (13, "D13", PinKind::Gpio, &["GPIO", "LED_BUILTIN", "SCK"], None, None),
        (100, "3V3", PinKind::Power, &["3.3V_OUT"], None, Some(3.3)),
        (105, "AREF", PinKind::Adc, &["AREF"], None, None),
        (14, "A0", PinKind::Adc, &["ADC0"], None, None),
        (15, "A1", PinKind::Adc, &["ADC1"], None, None),
        (16, "A2", PinKind::Adc, &["ADC2"], None, None),
        (17, "A3", PinKind::Adc, &["ADC3"], None, None),
        (18, "A4", PinKind::Gpio, &["ADC4", "I2C_SDA"], Some("I2C0_SDA"), None),
        (19, "A5", PinKind::Gpio, &["ADC5", "I2C_SCL"], Some("I2C0_SCL"), None),
        (20, "A6", PinKind::InputOnly, &["ADC6"], None, None),
        (21, "A7", PinKind::InputOnly, &["ADC7"], None, None),
        (101, "5V", PinKind::Power, &["5V_OUT"], None, Some(5.0)),
        (106, "RST", PinKind::InputOnly, &["RESET"], None, None),
        (102, "GND", PinKind::Ground, &["GND"], None, Some(0.0)),
        (104, "VIN", PinKind::Power, &["VIN"], None, Some(9.0)),
    ];
    let right_defs: [PinRow; 15] = [
        (12, "D12", PinKind::Gpio, &["GPIO", "MISO"], None, None),
        (11, "D11", PinKind::Gpio, &["GPIO", "PWM", "MOSI"], None, None),
        (10, "D10", PinKind::Gpio, &["GPIO", "PWM", "SS"], None, None),
        (9, "D9", PinKind::Gpio, &["GPIO", "PWM"], None, None),
        (8, "D8", PinKind::Gpio, &["GPIO"], None, None),
        (7, "D7", PinKind::Gpio, &["GPIO"], None, None),
        (6, "D6", PinKind::Gpio, &["GPIO", "PWM"], None, None),
        (5, "D5", PinKind::Gpio, &["GPIO", "PWM"], None, None),
        (4, "D4", PinKind::Gpio, &["GPIO"], None, None),
        (3, "D3", PinKind::Gpio, &["GPIO", "PWM"], None, None),
        (2, "D2", PinKind::Gpio, &["GPIO", "INT0"], None, None),
        (103, "GND2", PinKind::Ground, &["GND"], None, Some(0.0)),
        (107, "RST2", PinKind::InputOnly, &["RESET"], None, None),
        (0, "D0", PinKind::Gpio, &["UART_RX"], None, None),
        (1, "D1", PinKind::Gpio, &["UART_TX"], None, None),
    ];
    build_dual_header_board(
        "arduino-nano",
        "Arduino Nano (ATmega328P)",
        "Arduino",
        0.00762,
        0.0058,
        &left_defs,
        &right_defs,
        vec![],
        PowerSpec { logic_v: 5.0, vin: 5.0, max_ma: 500 },
    )
}

fn default_rp2040_pico_board() -> BoardDef {
    let left_defs: [PinRow; 15] = [
        (0, "GP0", PinKind::Gpio, &["GPIO", "UART0_TX", "I2C0_SDA"], None, None),
        (1, "GP1", PinKind::Gpio, &["GPIO", "UART0_RX", "I2C0_SCL"], None, None),
        (102, "GND", PinKind::Ground, &["GND"], None, Some(0.0)),
        (2, "GP2", PinKind::Gpio, &["GPIO", "SPI0_SCK"], None, None),
        (3, "GP3", PinKind::Gpio, &["GPIO", "SPI0_TX"], None, None),
        (4, "GP4", PinKind::Gpio, &["GPIO", "I2C0_SDA"], None, None),
        (5, "GP5", PinKind::Gpio, &["GPIO", "I2C0_SCL"], None, None),
        (103, "GND2", PinKind::Ground, &["GND"], None, Some(0.0)),
        (6, "GP6", PinKind::Gpio, &["GPIO", "PWM3A"], None, None),
        (7, "GP7", PinKind::Gpio, &["GPIO", "PWM3B"], None, None),
        (8, "GP8", PinKind::Gpio, &["GPIO", "PWM4A"], None, None),
        (9, "GP9", PinKind::Gpio, &["GPIO", "PWM4B"], None, None),
        (10, "GP10", PinKind::Gpio, &["GPIO", "SPI1_SCK"], None, None),
        (11, "GP11", PinKind::Gpio, &["GPIO", "SPI1_TX"], None, None),
        (12, "GP12", PinKind::Gpio, &["GPIO", "SPI1_RX"], None, None),
    ];
    let right_defs: [PinRow; 15] = [
        (101, "VBUS", PinKind::Power, &["5V_USB"], None, Some(5.0)),
        (104, "VSYS", PinKind::Power, &["VSYS"], None, Some(5.0)),
        (105, "GND3", PinKind::Ground, &["GND"], None, Some(0.0)),
        (100, "3V3", PinKind::Power, &["3.3V_OUT"], None, Some(3.3)),
        (28, "GP28", PinKind::Adc, &["ADC2", "GPIO"], None, None),
        (27, "GP27", PinKind::Adc, &["ADC1", "GPIO"], None, None),
        (26, "GP26", PinKind::Adc, &["ADC0", "GPIO"], None, None),
        (25, "GP25", PinKind::Gpio, &["LED_BUILTIN"], None, None),
        (22, "GP22", PinKind::Gpio, &["GPIO"], None, None),
        (21, "GP21", PinKind::Gpio, &["GPIO", "I2C0_SCL"], None, None),
        (20, "GP20", PinKind::Gpio, &["GPIO", "I2C0_SDA"], None, None),
        (19, "GP19", PinKind::Gpio, &["GPIO", "SPI0_TX"], None, None),
        (18, "GP18", PinKind::Gpio, &["GPIO", "SPI0_SCK"], None, None),
        (17, "GP17", PinKind::Gpio, &["GPIO", "SPI0_CS"], None, None),
        (16, "GP16", PinKind::Gpio, &["GPIO", "SPI0_RX"], None, None),
    ];
    build_dual_header_board(
        "rp2040-pico",
        "Raspberry Pi Pico (RP2040)",
        "Raspberry Pi",
        0.00889,
        0.0058,
        &left_defs,
        &right_defs,
        vec![],
        PowerSpec { logic_v: 3.3, vin: 5.0, max_ma: 300 },
    )
}

fn default_rp2040_zero_board() -> BoardDef {
    let mut pins = Vec::new();
    let mut anchors = BTreeMap::new();
    let pin_y = 0.0058;

    // Pin pitch 2.54mm, header spacing 15.24mm (header_x = 7.62mm = 3 perfboard pitches each side)
    let header_x = 0.00762;

    type PinSpec<'a> = (u32, &'a str, PinKind, &'a [&'a str], Option<&'a str>, Option<f32>);

    // 9 pins on the left edge:
    // (pin_id, pin_name, kind, functions, bus, voltage)
    let left_pins: [PinSpec; 9] = [
        (101, "5V", PinKind::Power, &["5V_VIN", "VBUS"], None, Some(5.0)),
        (102, "GND", PinKind::Ground, &["GND"], None, Some(0.0)),
        (100, "3V3", PinKind::Power, &["3.3V_OUT"], None, Some(3.3)),
        (29, "GP29", PinKind::Adc, &["ADC3", "GPIO"], None, None),
        (28, "GP28", PinKind::Adc, &["ADC2", "GPIO"], None, None),
        (27, "GP27", PinKind::Adc, &["ADC1", "GPIO", "I2C1_SCL"], Some("I2C1_SCL"), None),
        (26, "GP26", PinKind::Adc, &["ADC0", "GPIO", "I2C1_SDA"], Some("I2C1_SDA"), None),
        (15, "GP15", PinKind::Gpio, &["GPIO", "SPI1_TX", "I2C1_SCL"], Some("SPI1_TX"), None),
        (14, "GP14", PinKind::Gpio, &["GPIO", "SPI1_SCK", "I2C1_SDA"], Some("SPI1_SCK"), None),
    ];

    // Left z coordinates from top (z = -0.01016) down to bottom (z = 0.01016) in 2.54mm steps:
    for (idx, &(pid, pname, kind, funcs, bus, voltage)) in left_pins.iter().enumerate() {
        let z = -0.01016 + (idx as f32) * 0.00254;
        let key = pname.to_lowercase();
        anchors.insert(
            key.clone(),
            Anchor {
                pos: [-header_x, pin_y, z],
                normal: [0.0, 1.0, 0.0],
            },
        );
        pins.push(BoardPin {
            id: pid,
            name: pname.to_string(),
            kind,
            anchor: Some(key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(|s| s.to_string()),
            voltage,
        });
    }

    // 9 pins on the right edge (GP0..GP8):
    let right_pins: [PinSpec; 9] = [
        (0, "GP0", PinKind::Gpio, &["GPIO", "SPI0_RX", "I2C0_SDA", "UART0_TX"], Some("UART0_TX"), None),
        (1, "GP1", PinKind::Gpio, &["GPIO", "SPI0_CSn", "I2C0_SCL", "UART0_RX"], Some("UART0_RX"), None),
        (2, "GP2", PinKind::Gpio, &["GPIO", "SPI0_SCK", "I2C1_SDA"], Some("SPI0_SCK"), None),
        (3, "GP3", PinKind::Gpio, &["GPIO", "SPI0_TX", "I2C1_SCL"], Some("SPI0_TX"), None),
        (4, "GP4", PinKind::Gpio, &["GPIO", "SPI0_RX", "I2C0_SDA", "UART1_TX"], Some("UART1_TX"), None),
        (5, "GP5", PinKind::Gpio, &["GPIO", "SPI0_CSn", "I2C0_SCL", "UART1_RX"], Some("UART1_RX"), None),
        (6, "GP6", PinKind::Gpio, &["GPIO", "SPI0_SCK", "I2C1_SDA"], None, None),
        (7, "GP7", PinKind::Gpio, &["GPIO", "SPI0_TX", "I2C1_SCL"], None, None),
        (8, "GP8", PinKind::Gpio, &["GPIO", "SPI1_RX", "I2C0_SDA", "UART1_TX"], None, None),
    ];

    for (idx, &(pid, pname, kind, funcs, bus, voltage)) in right_pins.iter().enumerate() {
        let z = -0.01016 + (idx as f32) * 0.00254;
        let key = pname.to_lowercase();
        anchors.insert(
            key.clone(),
            Anchor {
                pos: [header_x, pin_y, z],
                normal: [0.0, 1.0, 0.0],
            },
        );
        pins.push(BoardPin {
            id: pid,
            name: pname.to_string(),
            kind,
            anchor: Some(key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(|s| s.to_string()),
            voltage,
        });
    }

    type BottomPinSpec<'a> = (u32, &'a str, PinKind, &'a [&'a str], Option<&'a str>, Option<f32>, f32);

    // 5 castellated pins along the bottom edge (GP13, GP12, GP11, GP10, GP9) at z = 0.01016:
    let bottom_pins: [BottomPinSpec; 5] = [
        (13, "GP13", PinKind::Gpio, &["GPIO", "SPI1_CSn", "I2C0_SCL", "UART0_RX"], Some("UART0_RX"), None, -0.00508),
        (12, "GP12", PinKind::Gpio, &["GPIO", "SPI1_RX", "I2C0_SDA", "UART0_TX"], Some("UART0_TX"), None, -0.00254),
        (11, "GP11", PinKind::Gpio, &["GPIO", "SPI1_TX", "I2C1_SCL"], Some("SPI1_TX"), None, 0.0),
        (10, "GP10", PinKind::Gpio, &["GPIO", "SPI1_SCK", "I2C1_SDA"], None, None, 0.00254),
        (9, "GP9", PinKind::Gpio, &["GPIO", "SPI1_CSn", "I2C0_SCL", "UART1_RX"], None, None, 0.00508),
    ];

    for &(pid, pname, kind, funcs, bus, voltage, x_pos) in &bottom_pins {
        let key = pname.to_lowercase();
        anchors.insert(
            key.clone(),
            Anchor {
                pos: [x_pos, pin_y, 0.01016],
                normal: [0.0, 1.0, 0.0],
            },
        );
        pins.push(BoardPin {
            id: pid,
            name: pname.to_string(),
            kind,
            anchor: Some(key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(|s| s.to_string()),
            voltage,
        });
    }

    // Rear / Bottom Side Test Pads & Castellations (shown in bottom graphic of user image):
    // From top of back to bottom: GND, GP25, GP24, GP23, GP22, GP21, GP20, GP19, GP18, GP17
    // These have solder pad anchors on the bottom of the PCB (-y)
    let bottom_pad_defs: [PinSpec; 10] = [
        (9904, "GND_BOT", PinKind::Ground, &["GND"], None, Some(0.0)),
        (25, "GP25", PinKind::Gpio, &["GPIO"], None, None),
        (24, "GP24", PinKind::Gpio, &["GPIO"], None, None),
        (23, "GP23", PinKind::Gpio, &["GPIO"], None, None),
        (22, "GP22", PinKind::Gpio, &["GPIO"], None, None),
        (21, "GP21", PinKind::Gpio, &["GPIO", "I2C0_SCL"], Some("I2C0_SCL"), None),
        (20, "GP20", PinKind::Gpio, &["GPIO", "I2C0_SDA"], Some("I2C0_SDA"), None),
        (19, "GP19", PinKind::Gpio, &["GPIO", "SPI0_TX", "I2C1_SCL"], Some("SPI0_TX"), None),
        (18, "GP18", PinKind::Gpio, &["GPIO", "SPI0_SCK", "I2C1_SDA"], Some("SPI0_SCK"), None),
        (17, "GP17", PinKind::Gpio, &["GPIO", "SPI0_CSn", "I2C0_SCL", "UART0_RX"], Some("UART0_RX"), None),
    ];

    for (idx, &(pid, pname, kind, funcs, bus, voltage)) in bottom_pad_defs.iter().enumerate() {
        let z = -0.0065 + (idx as f32) * 0.0014;
        let key = pname.to_lowercase();
        anchors.insert(
            key.clone(),
            Anchor {
                pos: [0.0035, 0.0, z],
                normal: [0.0, -1.0, 0.0],
            },
        );
        pins.push(BoardPin {
            id: pid,
            name: pname.to_string(),
            kind,
            anchor: Some(key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(|s| s.to_string()),
            voltage,
        });
    }

    BoardDef {
        id: "waveshare-rp2040-zero".to_string(),
        name: "Waveshare RP2040-Zero".to_string(),
        vendor: "Waveshare".to_string(),
        model: "procedural".to_string(),
        pins,
        buses: vec![
            BusDef {
                name: "I2C0".to_string(),
                protocol: "i2c".to_string(),
                pins: BTreeMap::from([("sda".to_string(), 0), ("scl".to_string(), 1)]),
            },
            BusDef {
                name: "I2C1".to_string(),
                protocol: "i2c".to_string(),
                pins: BTreeMap::from([("sda".to_string(), 2), ("scl".to_string(), 3)]),
            },
            BusDef {
                name: "SPI0".to_string(),
                protocol: "spi".to_string(),
                pins: BTreeMap::from([
                    ("miso".to_string(), 0),
                    ("cs".to_string(), 1),
                    ("sck".to_string(), 2),
                    ("mosi".to_string(), 3),
                ]),
            },
        ],
        power: PowerSpec { logic_v: 3.3, vin: 5.0, max_ma: 300 },
        anchors,
    }
}

fn default_stm32_bluepill_board() -> BoardDef {
    let left_defs: [PinRow; 15] = [
        (100, "3V3", PinKind::Power, &["3.3V_OUT"], None, Some(3.3)),
        (13, "PC13", PinKind::Gpio, &["GPIO", "LED_BUILTIN"], None, None),
        (14, "PC14", PinKind::Gpio, &["OSC32_IN"], None, None),
        (15, "PC15", PinKind::Gpio, &["OSC32_OUT"], None, None),
        (0, "PA0", PinKind::Adc, &["ADC0", "TIM2_CH1"], None, None),
        (1, "PA1", PinKind::Adc, &["ADC1", "TIM2_CH2"], None, None),
        (2, "PA2", PinKind::Gpio, &["USART2_TX", "PWM"], None, None),
        (3, "PA3", PinKind::Gpio, &["USART2_RX", "PWM"], None, None),
        (4, "PA4", PinKind::Gpio, &["SPI1_NSS"], None, None),
        (5, "PA5", PinKind::Gpio, &["SPI1_SCK"], None, None),
        (6, "PA6", PinKind::Gpio, &["SPI1_MISO"], None, None),
        (7, "PA7", PinKind::Gpio, &["SPI1_MOSI"], None, None),
        (102, "GND", PinKind::Ground, &["GND"], None, Some(0.0)),
        (103, "GND2", PinKind::Ground, &["GND"], None, Some(0.0)),
        (101, "5V", PinKind::Power, &["5V_USB"], None, Some(5.0)),
    ];
    let right_defs: [PinRow; 15] = [
        (104, "GND3", PinKind::Ground, &["GND"], None, Some(0.0)),
        (16, "PB12", PinKind::Gpio, &["SPI2_NSS"], None, None),
        (17, "PB13", PinKind::Gpio, &["SPI2_SCK"], None, None),
        (18, "PB14", PinKind::Gpio, &["SPI2_MISO"], None, None),
        (19, "PB15", PinKind::Gpio, &["SPI2_MOSI"], None, None),
        (8, "PA8", PinKind::Gpio, &["TIM1_CH1", "PWM"], None, None),
        (9, "PA9", PinKind::Gpio, &["USART1_TX"], None, None),
        (10, "PA10", PinKind::Gpio, &["USART1_RX"], None, None),
        (11, "PA11", PinKind::Gpio, &["USB_DM"], None, None),
        (12, "PA12", PinKind::Gpio, &["USB_DP"], None, None),
        (20, "PB6", PinKind::Gpio, &["I2C1_SCL"], Some("I2C0_SCL"), None),
        (21, "PB7", PinKind::Gpio, &["I2C1_SDA"], Some("I2C0_SDA"), None),
        (22, "PB8", PinKind::Gpio, &["CAN_RX", "PWM"], None, None),
        (23, "PB9", PinKind::Gpio, &["CAN_TX", "PWM"], None, None),
        (105, "3V3_R", PinKind::Power, &["3.3V_OUT"], None, Some(3.3)),
    ];
    build_dual_header_board(
        "stm32-bluepill",
        "STM32F103C8 Blue Pill",
        "STMicroelectronics",
        0.00762,
        0.0058,
        &left_defs,
        &right_defs,
        vec![],
        PowerSpec { logic_v: 3.3, vin: 5.0, max_ma: 300 },
    )
}

#[allow(clippy::too_many_arguments)]
fn build_dual_header_board(
    id: &str,
    name: &str,
    vendor: &str,
    header_x: f32,
    pin_y: f32,
    left_defs: &[PinRow],
    right_defs: &[PinRow],
    buses: Vec<BusDef>,
    power: PowerSpec,
) -> BoardDef {
    let mut pins = Vec::new();
    let mut anchors = BTreeMap::new();
    let half = (left_defs.len() as i32) / 2;

    for (idx, &(pid, pname, kind, funcs, bus, voltage)) in left_defs.iter().enumerate() {
        let z = ((idx as i32) - half) as f32 * 0.00254;
        let key = pname.to_lowercase();
        anchors.insert(key.clone(), Anchor { pos: [-header_x, pin_y, z], normal: [0.0, 1.0, 0.0] });
        pins.push(BoardPin {
            id: pid,
            name: pname.to_string(),
            kind,
            anchor: Some(key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(str::to_string),
            voltage,
        });
    }
    for (idx, &(pid, pname, kind, funcs, bus, voltage)) in right_defs.iter().enumerate() {
        let z = ((idx as i32) - half) as f32 * 0.00254;
        let key = pname.to_lowercase();
        anchors.insert(key.clone(), Anchor { pos: [header_x, pin_y, z], normal: [0.0, 1.0, 0.0] });
        pins.push(BoardPin {
            id: pid,
            name: pname.to_string(),
            kind,
            anchor: Some(key),
            functions: funcs.iter().map(|s| (*s).to_string()).collect(),
            bus: bus.map(str::to_string),
            voltage,
        });
    }

    BoardDef {
        id: id.to_string(),
        name: name.to_string(),
        vendor: vendor.to_string(),
        model: "procedural".to_string(),
        pins,
        buses,
        power,
        anchors,
    }
}

fn default_led(id: &str, name: &str, color: [f32; 3]) -> ComponentDef {
    ComponentDef {
        id: id.to_string(),
        name: name.to_string(),
        category: ComponentCategory::Led,
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "anode".to_string(), name: "Anode (+)".to_string(), role: PinRole::Anode, anchor: Some("anode".to_string()) },
            ComponentPin { id: "cathode".to_string(), name: "Cathode (-)".to_string(), role: PinRole::Cathode, anchor: Some("cathode".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Led, forward_voltage: 2.0, forward_current_ma: 20.0, color, glow_intensity: 1.0, resistance_ohm: None },
        anchors: BTreeMap::from([
            ("anode".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("cathode".to_string(), Anchor { pos: [0.00254, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_led_rgb() -> ComponentDef {
    ComponentDef {
        id: "led-rgb".to_string(),
        name: "LED RGB (Common Cathode)".to_string(),
        category: ComponentCategory::Led,
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "r".to_string(), name: "Red".to_string(), role: PinRole::Red, anchor: Some("r".to_string()) },
            ComponentPin { id: "cathode".to_string(), name: "Common (-)".to_string(), role: PinRole::Cathode, anchor: Some("cathode".to_string()) },
            ComponentPin { id: "g".to_string(), name: "Green".to_string(), role: PinRole::Green, anchor: Some("g".to_string()) },
            ComponentPin { id: "b".to_string(), name: "Blue".to_string(), role: PinRole::Blue, anchor: Some("b".to_string()) },
        ],
        sim: SimSpec { kind: SimType::RgbLed, forward_voltage: 2.1, forward_current_ma: 20.0, color: [1.0, 1.0, 1.0], glow_intensity: 1.0, resistance_ohm: None },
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
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "a".to_string(), name: "Pin A".to_string(), role: PinRole::TerminalA, anchor: Some("a".to_string()) },
            ComponentPin { id: "b".to_string(), name: "Pin B".to_string(), role: PinRole::TerminalB, anchor: Some("b".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Button, forward_voltage: 0.0, forward_current_ma: 0.0, color: [0.88, 0.22, 0.20], glow_intensity: 0.0, resistance_ohm: None },
        anchors: BTreeMap::from([
            ("a".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("b".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_joystick() -> ComponentDef {
    ComponentDef {
        id: "joystick-ky023".to_string(),
        name: "Joystick Module (KY-023)".to_string(),
        category: ComponentCategory::Sensor,
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
            ComponentPin { id: "vcc".to_string(), name: "+5V".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "vrx".to_string(), name: "VRx".to_string(), role: PinRole::Signal, anchor: Some("vrx".to_string()) },
            ComponentPin { id: "vry".to_string(), name: "VRy".to_string(), role: PinRole::Signal, anchor: Some("vry".to_string()) },
            ComponentPin { id: "sw".to_string(), name: "SW".to_string(), role: PinRole::Signal, anchor: Some("sw".to_string()) },
        ],
        sim: SimSpec {
            kind: SimType::Button,
            forward_voltage: 0.0,
            forward_current_ma: 0.0,
            color: [0.16, 0.17, 0.20],
            glow_intensity: 0.0,
            resistance_ohm: None,
        },
        anchors: BTreeMap::from([
            ("gnd".to_string(), Anchor { pos: [-0.00508, 0.0046, -0.01270], normal: [0.0, 1.0, 0.0] }),
            ("vcc".to_string(), Anchor { pos: [-0.00254, 0.0046, -0.01270], normal: [0.0, 1.0, 0.0] }),
            ("vrx".to_string(), Anchor { pos: [0.0, 0.0046, -0.01270], normal: [0.0, 1.0, 0.0] }),
            ("vry".to_string(), Anchor { pos: [0.00254, 0.0046, -0.01270], normal: [0.0, 1.0, 0.0] }),
            ("sw".to_string(),  Anchor { pos: [0.00508, 0.0046, -0.01270], normal: [0.0, 1.0, 0.0] }),
        ]),
    }
}

fn default_resistor() -> ComponentDef {
    ComponentDef {
        id: "resistor-220".to_string(),
        name: "Resistor 220 Ohm".to_string(),
        category: ComponentCategory::Passive,
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "p1".to_string(), name: "Lead 1".to_string(), role: PinRole::TerminalA, anchor: Some("p1".to_string()) },
            ComponentPin { id: "p2".to_string(), name: "Lead 2".to_string(), role: PinRole::TerminalB, anchor: Some("p2".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Resistor, forward_voltage: 0.0, forward_current_ma: 0.0, color: [0.85, 0.74, 0.54], glow_intensity: 0.0, resistance_ohm: Some(220.0) },
        anchors: BTreeMap::from([
            ("p1".to_string(), Anchor { pos: [-0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("p2".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_oled() -> ComponentDef {
    ComponentDef {
        id: "oled-ssd1306".to_string(),
        name: "OLED 0.96\" SSD1306".to_string(),
        category: ComponentCategory::Display,
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "scl".to_string(), name: "SCL".to_string(), role: PinRole::Scl, anchor: Some("scl".to_string()) },
            ComponentPin { id: "sda".to_string(), name: "SDA".to_string(), role: PinRole::Sda, anchor: Some("sda".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Display, forward_voltage: 3.3, forward_current_ma: 15.0, color: [0.20, 0.80, 1.0], glow_intensity: 0.8, resistance_ohm: None },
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
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "pwm".to_string(), name: "PWM".to_string(), role: PinRole::Signal, anchor: Some("pwm".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Servo, forward_voltage: 5.0, forward_current_ma: 120.0, color: [0.95, 0.65, 0.15], glow_intensity: 0.4, resistance_ohm: None },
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
        name: "Potentiometer 10k".to_string(),
        category: ComponentCategory::Passive,
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "wiper".to_string(), name: "OUT".to_string(), role: PinRole::Signal, anchor: Some("wiper".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Sensor, forward_voltage: 0.0, forward_current_ma: 1.0, color: [0.15, 0.45, 0.85], glow_intensity: 0.0, resistance_ohm: Some(10_000.0) },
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
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "anode".to_string(), name: "+".to_string(), role: PinRole::Anode, anchor: Some("anode".to_string()) },
            ComponentPin { id: "cathode".to_string(), name: "-".to_string(), role: PinRole::Cathode, anchor: Some("cathode".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Led, forward_voltage: 3.0, forward_current_ma: 15.0, color: [0.95, 0.72, 0.18], glow_intensity: 0.6, resistance_ohm: None },
        anchors: BTreeMap::from([
            ("anode".to_string(), Anchor { pos: [0.0, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
            ("cathode".to_string(), Anchor { pos: [0.00508, 0.0004, 0.0], normal: [0.0, 0.0, 1.0] }),
        ]),
    }
}

fn default_dht22() -> ComponentDef {
    ComponentDef {
        id: "dht22".to_string(),
        name: "DHT22 Temp/Hum".to_string(),
        category: ComponentCategory::Sensor,
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "data".to_string(), name: "DATA".to_string(), role: PinRole::Signal, anchor: Some("data".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Sensor, forward_voltage: 3.3, forward_current_ma: 2.0, color: [0.92, 0.94, 0.96], glow_intensity: 0.2, resistance_ohm: None },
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
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "trig".to_string(), name: "TRIG".to_string(), role: PinRole::Signal, anchor: Some("trig".to_string()) },
            ComponentPin { id: "echo".to_string(), name: "ECHO".to_string(), role: PinRole::Signal, anchor: Some("echo".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Sensor, forward_voltage: 5.0, forward_current_ma: 15.0, color: [0.10, 0.42, 0.84], glow_intensity: 0.3, resistance_ohm: None },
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
        model: "procedural".to_string(),
        pins: vec![
            ComponentPin { id: "vcc".to_string(), name: "VCC".to_string(), role: PinRole::Vcc, anchor: Some("vcc".to_string()) },
            ComponentPin { id: "gnd".to_string(), name: "GND".to_string(), role: PinRole::Gnd, anchor: Some("gnd".to_string()) },
            ComponentPin { id: "in".to_string(), name: "IN".to_string(), role: PinRole::Signal, anchor: Some("in".to_string()) },
        ],
        sim: SimSpec { kind: SimType::Relay, forward_voltage: 5.0, forward_current_ma: 70.0, color: [0.08, 0.50, 0.90], glow_intensity: 0.5, resistance_ohm: None },
        anchors: BTreeMap::from([
            ("vcc".to_string(), Anchor { pos: [-0.00254, 0.0038, 0.0127], normal: [0.0, 1.0, 0.0] }),
            ("gnd".to_string(), Anchor { pos: [0.0, 0.0038, 0.0127], normal: [0.0, 1.0, 0.0] }),
            ("in".to_string(), Anchor { pos: [0.00254, 0.0038, 0.0127], normal: [0.0, 1.0, 0.0] }),
        ]),
    }
}

type SensorPinDef = (&'static str, &'static str, PinRole, [f32; 3], [f32; 3]);

fn default_sensor(
    id: &str,
    name: &str,
    color: [f32; 3],
    forward_voltage: f32,
    forward_current_ma: f32,
    pin_defs: &[SensorPinDef],
) -> ComponentDef {
    let mut pins = Vec::with_capacity(pin_defs.len());
    let mut anchors = BTreeMap::new();
    for &(pid, pname, role, pos, normal) in pin_defs {
        pins.push(ComponentPin {
            id: pid.to_string(),
            name: pname.to_string(),
            role,
            anchor: Some(pid.to_string()),
        });
        anchors.insert(pid.to_string(), Anchor { pos, normal });
    }
    ComponentDef {
        id: id.to_string(),
        name: name.to_string(),
        category: ComponentCategory::Sensor,
        model: "procedural".to_string(),
        pins,
        sim: SimSpec {
            kind: SimType::Sensor,
            forward_voltage,
            forward_current_ma,
            color,
            glow_intensity: 0.25,
            resistance_ohm: None,
        },
        anchors,
    }
}

# T-PCB (Test Printed Circuit Board)

Desktop application for interactive 3D visualization, perfboard wiring, manual soldering, and real-time simulation of microcontroller circuits, written in Rust (`eframe` + `egui_dock` + `wgpu` + `tree-sitter`).

## Download (Prebuilt)

No Rust installation needed: download the latest archive from **[GitHub Releases](https://github.com/m4-ony/tpcb/releases/latest)**, extract it, and run `tpcb-app.exe` (Windows) or `./tpcb-app` (Linux). Keep the `assets/` folder next to the executable.

## Overview

- **3D Viewport (`wgpu 30`)**: Offscreen RGBA8 + Depth32Float pipeline sharing the `eframe` GPU device, PBR-lit shader, double-sided custom-sized perfboard (`2.54 mm` pitch), optional underside 3D window, Blender-style Orbit/Pan/Zoom camera, ray-cast pin/component picking, manual solder traces, and 3D Bezier wire splines with signal pulse visualization.
- **3D Labels & Diagnostics**: Toggleable floating 3D pin labels and component name labels (`L`), live status badges above active parts (e.g. LED brightness, servo angle, potentiometer voltage/resistance), and toggleable 3D AABB hitboxes (`H`).
- **Declarative Hardware Assets**:
  - **6 Boards** in `assets/boards/<id>/` (`board.json` + optional `model.glb`):
    - **ESP32 DevKit V1** (`esp32-devkit-v1`)
    - **Arduino Uno R3** (`arduino-uno`)
    - **Arduino Nano (ATmega328P)** (`arduino-nano`)
    - **Raspberry Pi Pico (RP2040)** (`rp2040-pico`)
    - **STM32F103C8 Blue Pill** (`stm32-bluepill`)
    - **Waveshare RP2040-Zero** (`waveshare-rp2040-zero`)
  - **31 Components** in `assets/components/<id>/` (`comp.json`, each with its own procedural 3D CAD model and hitbox):
    - **LEDs (5)**: Red, Green, Blue, Yellow (5mm), RGB (Common Cathode)
    - **Switches (1)**: Tactile Button (6mm)
    - **Displays (1)**: OLED 0.96" SSD1306 (I2C)
    - **Actuators (3)**: Micro Servo SG90, Piezo Buzzer (5V), Relay Module 5V
    - **Passive (2)**: Resistor 220 Ohm, Interactive **Potentiometer 10k** (rotatable 270° knob, drag/scroll in Use mode or Inspector slider, voltage divider + LED dimming + `analogRead`)
    - **Sensors (19)**: DHT22 Temp/Hum, HC-SR04 Ultrasonic, Joystick KY-023, BME280 Temp/Hum/Press, BMP280 Barometer, DS18B20 Temp Probe, PIR HC-SR501 Motion, MPU6050 IMU 6-Axis, LDR Photoresistor, BH1750 Lux Light, VL53L0X ToF Laser, MQ-2 Gas/Smoke, MQ-135 Air Quality, KY-038 Sound Mic, IR Obstacle FC-51, Soil Moisture Sensor, Rain Drop Sensor, Hall Magnetic (A3144), DS3231 RTC Module
  - Custom glTF 2.0 `.glb` board models can be imported via the **Board** menu or dropped into a board asset folder.
- **Code Editor & Simulation**:
  - `tree-sitter` syntax highlighting and transpilation across `Arduino C/C++`, `MicroPython`, and `Embedded Rust`, pin autocomplete, and serial monitor.
  - Non-blocking tick-based execution (`0.5x` to `100x`) with electrical netlist evaluation, `digitalRead` / `analogRead` (10-bit on Uno/Nano, 12-bit on ESP32/RP2040/STM32), potentiometer voltage-divider simulation, and pin conflict detection.
- **Project Format**: Portable `.tpcb` ZIP archive (`manifest.json`, `scene.json`, `code/*`), BOM CSV export, and Undo/Redo.

## Build & Run

Requires **Rust (stable)** via [rustup.rs](https://rustup.rs) and the **MSVC C++ Build Tools** on Windows (needed for `tree-sitter` and linking). If `cargo` is not installed, `build.ps1 run` automatically falls back to launching an existing prebuilt `target\debug\tpcb-app.exe` (or `target\release\tpcb-app.exe`). It also checks `%USERPROFILE%\.cargo\bin` if Cargo is not yet in `PATH`.

### PowerShell
```powershell
.\build.ps1 run        # Build and run (Debug, default)
.\build.ps1 run-rel    # Build and run (Release)
.\build.ps1 release    # Build target\release\tpcb-app.exe
.\build.ps1 test       # Run workspace unit and integration tests
.\build.ps1 check      # Run cargo clippy (-D warnings)
```

### Batch (Windows CMD)
```bat
build.bat
build.bat release
build.bat test
```

### VS Code
- Open the workspace in VS Code and install the recommended extensions in `.vscode/extensions.json` (`rust-analyzer`, `CodeLLDB`).
- `Ctrl+Shift+B` runs the default build task (`T-PCB: Build (Debug)`).
- `F5` launches `tpcb-app` under the debugger (`CodeLLDB` or `Windows MSVC`).

### Cargo
```bash
cargo run -p tpcb-app --release
```

## Keybindings

| Key | Action |
|---|---|
| `V` / `U` / `W` / `T` | Select / Use / Wire / Solder mode |
| `Space` | Play / Pause simulation |
| `RMB` | Orbit 3D camera |
| `MMB` | Pan 3D camera |
| `Scroll` | Zoom (or turn hovered potentiometer in Use mode) |
| `LMB Drag` (Use mode) | Turn potentiometer knob (`0%–100%`) |
| `LMB Click` (Use mode) | Press/release tactile buttons |
| `LMB Pin -> Pin` (Wire) | Connect 3D spline wire |
| `L` / `H` | Toggle 3D pin & component labels / 3D hitboxes |
| `F` | Focus camera on selection or board |
| `G` / `R` / `Del` | Move / Rotate 90° / Delete component (Select mode) |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo |
| `Ctrl+S` / `Ctrl+O` | Save / Open `.tpcb` project |

## Workspace Layout

- `crates/tpcb-core` — Data models, asset registry (6 boards, 31 components), pin conflict analysis, `.tpcb` ZIP I/O, undo stack
- `crates/tpcb-sim` — Tick engine, `tree-sitter` AST runtime (`digitalRead` / `analogRead`), electrical netlist & potentiometer voltage-divider solver
- `crates/tpcb-editor` — `tree-sitter` syntax highlighter, multi-language transpiler, code editor widget, serial monitor
- `crates/tpcb-render` — `wgpu 30` offscreen 3D renderer, glTF loader, procedural CAD models & silkscreen textures, orbit camera, ray picking, 3D wire splines
- `crates/tpcb-ui` — Dark CAD theme, `egui_dock` layout, asset browser, drag & drop, interactive inspector, 3D labels
- `crates/tpcb-app` — Native desktop entry point (`eframe`), menu bar, file dialogs, example projects

## License

MIT License — Copyright (c) 2026 m4r7dev & OnyVeX

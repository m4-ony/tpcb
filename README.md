# T-PCB (Test Printed Circuit Board)

Desktop application for interactive 3D visualization, wiring, and real-time simulation of microcontroller circuits, written in Rust (`eframe` + `egui_dock` + `wgpu` + `tree-sitter`).

## Overview

- **3D Viewport (`wgpu 30`)**: Offscreen RGBA8 + Depth32Float pipeline sharing the `eframe` GPU device, PBR-lit shader, Blender-style Orbit/Pan/Zoom camera, ray-cast pin/component picking, and 3D Bezier wire splines with signal pulse visualization.
- **Declarative Hardware Assets**:
  - Boards in `assets/boards/<id>/` (`board.json` + `model.glb`) — includes 1:1 dimensional replicas of **ESP32 DevKit V1** and **Arduino Uno R3**.
  - Components in `assets/components/<id>/` (`comp.json` + `model.glb`) — includes **LED Red (5mm)**, **RGB LED**, **Tactile Button**, **Resistor 220 Ohm**, **OLED SSD1306**, and **Servo SG90**.
  - Any standard glTF 2.0 `.glb` model exported from Blender or KiCad can be dropped directly into an asset folder.
- **Code Editor & Simulation**:
  - `tree-sitter` syntax highlighting (`Arduino C/C++`, `MicroPython`, `Embedded Rust`), pin autocomplete, and serial monitor.
  - Non-blocking tick-based execution (`0.5x` to `100x`) with electrical netlist evaluation and conflict detection.
- **Project Format**: Portable `.tpcb` ZIP archive (`manifest.json`, `scene.json`, `code/*`), BOM CSV export, and Undo/Redo.

## Build & Run

Requires **Rust (stable)** via [rustup.rs](https://rustup.rs).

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
| `Space` | Play / Pause simulation |
| `RMB / MMB` | Orbit 3D camera |
| `Shift + RMB` | Pan 3D camera |
| `Scroll` | Zoom |
| `LMB Pin -> Pin` | Connect 3D spline wire |
| `F` | Focus camera on selection or board |
| `G` / `R` / `Del` | Move / Rotate 45 deg / Delete component |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo |
| `Ctrl+S` / `Ctrl+O` | Save / Open `.tpcb` project |

## Workspace Layout

- `crates/tpcb-core` — Data models, asset registry, 1:1 procedural GLB builder, pin conflict analysis, `.tpcb` ZIP I/O, undo stack
- `crates/tpcb-sim` — Tick engine, `tree-sitter` AST runtime, electrical netlist solver
- `crates/tpcb-editor` — `tree-sitter` syntax highlighter, code editor widget, serial monitor
- `crates/tpcb-render` — `wgpu 30` offscreen 3D renderer, glTF loader, orbit camera, ray picking, 3D wire splines
- `crates/tpcb-ui` — Dark CAD theme, `egui_dock` layout, asset browser, drag & drop, inspector
- `crates/tpcb-app` — Native desktop entry point (`eframe`), menu bar, file dialogs, example projects

## License

MIT License — Copyright (c) 2026 m4r7dev & OnyVeX

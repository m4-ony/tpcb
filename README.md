# ⚡ T-PCB – Test Printed Circuit Board

> **Simulate before you solder.**  
> Interaktive 3D-Visualisierung, Verkabelung und Echtzeit-Simulation von Mikrocontrollern in Rust (`egui` + `egui_dock` + `wgpu` + `tree-sitter`).

---

## ✨ Features (MVP / M1)

- **Echtzeit-3D-Viewport (`wgpu 30`)**: PBR-inspiriertes Shading, Blender-Style Orbit/Pan/Zoom-Kamera, 3D-Pin-Labels, Ray-Casting für präzises Pin-Picking und 3D-Bezier-Kabel mit animierten Signalpulsen.
- **Deklaratives Asset-System (Kein Rust-Code nötig)**:
  - Boards in `assets/boards/<id>/` (`board.json` + `model.glb`) — inkl. **ESP32 DevKit V1** und **Arduino Uno R3**.
  - Komponenten in `assets/components/<id>/` (`comp.json` + `model.glb`) — inkl. **LED Red**, **RGB LED**, **Tactile Button**, **Widerstand 220 Ω**, **OLED SSD1306** und **Micro Servo SG90**.
- **Code-Editor & Deterministische Simulation**:
  - `tree-sitter`-basiertes Syntax-Highlighting (`Arduino C/C++`, `MicroPython`, `Embedded Rust`) + Pin-Autocomplete.
  - Nicht-blockierende Tick-Ausführung (`setup()`, `loop()`, `pinMode`, `digitalWrite`, `digitalRead`, `analogWrite`, `delay`, `Serial.println`) mit variabler Geschwindigkeit (`0.5×` bis `100×`).
- **Elektrische Prüfung & Projektformat**:
  - Automatische Pin-Konflikterkennung (3V3/GND-Kurzschluss, Multi-Output-Kollisionen).
  - Portables `.tpcb` ZIP-Projektformat (`manifest.json`, `scene.json`, `code/*`) + CSV-BOM-Export + Undo/Redo (`Ctrl+Z` / `Ctrl+Y`).

---

## 🚀 Build & Ausführung

Voraussetzung: **Rust (stable)** über [rustup.rs](https://rustup.rs).

### Option 1: Per PowerShell-Skript (`build.ps1`)
```powershell
.\build.ps1 run        # Baut & startet T-PCB im Debug-Modus (Standard)
.\build.ps1 run-rel    # Baut & startet T-PCB im optimierten Release-Modus (empfohlen für 60 FPS)
.\build.ps1 release    # Erstellt target\release\tpcb-app.exe
.\build.ps1 test       # Führt alle Unit- & Integrationstests aus
.\build.ps1 check      # Führt cargo clippy über alle Workspace-Crates aus
```

### Option 2: Per Batch-Datei (`build.bat`)
Einfach Doppelklick auf `build.bat` im Explorer oder im Terminal:
```bat
build.bat
build.bat release
build.bat test
```

### Option 3: Per VS Code (`.vscode/` vorkonfiguriert)
1. Projektordner in **VS Code** öffnen und empfohlene Erweiterungen installieren (`rust-lang.rust-analyzer`, `vadimcn.vscode-lldb`).
2. **`Ctrl + Shift + B`** drücken → Standard-Task `T-PCB: Build (Debug)` kompiliert den Workspace.
3. **`F5`** drücken → Startet `tpcb-app` direkt mit angeschlossenem Debugger (`CodeLLDB` oder `Windows MSVC`).
4. Weitere Tasks über `Terminal -> Run Task...`: `T-PCB: Run App (Release)`, `T-PCB: Run Unit Tests`, `T-PCB: Check & Clippy`.

### Option 4: Direkt über Cargo
```bash
cargo run -p tpcb-app --release
```

---

## ⌨️ Tastenkürzel (Blender-Style)

| Taste | Aktion |
|---|---|
| `Space` | Simulation Start / Pause |
| `Rechte / Mittlere Maustaste` | 3D-Kamera Orbit |
| `Shift + Rechte Maustaste` | 3D-Kamera Pan |
| `Mausrad` | Zoom |
| `Linksklick Pin A → Pin B` | Virtuelles 3D-Spline-Kabel ziehen |
| `F` | Kamera auf Auswahl / Board fokussieren |
| `G` / `R` / `Del` | Ausgewähltes Bauteil bewegen / um 45° drehen / löschen |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo |
| `Ctrl+S` / `Ctrl+O` | `.tpcb`-Projekt speichern / öffnen |

---

## 🗂 Workspace-Struktur

- `crates/tpcb-core` – Datenmodelle, JSON/GLB-Asset-Registry, prozeduraler GLB-2.0-Generator, Konflikt-Analyse, `.tpcb`-ZIP-I/O, Undo/Redo
- `crates/tpcb-sim` – Tick-basierte Simulations-Engine, `tree-sitter`-AST-Interpreter, elektrischer Netlist-Solver
- `crates/tpcb-editor` – `tree-sitter` Syntax-Highlighter, Code-Editor-Widget, Pin-Autocomplete, Serial-Monitor
- `crates/tpcb-render` – `wgpu 30` Offscreen-3D-Pipeline, glTF-Mesh-Import, Ray-Picking, 3D-Kabel-Splines
- `crates/tpcb-ui` – Blender-Dark-Theme, `egui_dock` 6-Panel-Workspace, Drag & Drop
- `crates/tpcb-app` – Native Desktop-Anwendung (`eframe`), Menüs, Dateidialoge, Beispielprojekte

## 📄 Lizenz

MIT License – Copyright (c) 2026 m4r7dev & OnyVeX

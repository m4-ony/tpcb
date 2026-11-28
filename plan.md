═══════════════════════════════════════════════════════════════
  T-PCB – Test Printed Circuit Board
  Projektplan v4 (REVISED ARCHITECTURE & BUILD READY)
═══════════════════════════════════════════════════════════════

Team: m4r7dev, OnyVeX
Repo: https://github.com/m4-ony/tpcb
Format: .tpcb

───────────────────────────────────────────────────────────────
ZIEL
───────────────────────────────────────────────────────────────
Desktop-Anwendung zur interaktiven 3D-Visualisierung und
Simulation von Mikrocontrollern. Nutzer wählen einen MC aus,
binden Komponenten an Pins an, schreiben Code und simulieren
die Schaltung – bevor sie Hardware kaufen.

Design-Referenz: Blender / CAD-Tools (Power-User, dunkles Theme)
Ziel: 60 FPS, < 100ms Interaktions-Latenz

───────────────────────────────────────────────────────────────
TECH-STACK (Rust-first)
───────────────────────────────────────────────────────────────
Sprache:        Rust (stable, 2024 Edition, Workspace Resolver 2)
UI:             egui 0.37 + egui_dock 0.22
               • Immediate Mode → Rust-idiomatisch
               • egui_dock → Blender-Style Dockable Panels
               • Rendering via eframe + egui-wgpu (gemeinsamer GPU-Pfad,
                 keine doppelte wgpu-Instanz)
3D-Rendering:   wgpu 30 (gfx-rs) + glam 0.34 + bytemuck
               • Offscreen Render-Target (RGBA8 + Depth32Float),
                 eingebettet als native egui-Textur im Dock-Tab
               • Vulkan → NVIDIA, AMD, Intel (Linux/Windows)
               • Metal  → Apple (macOS)
               • DX12   → NVIDIA, AMD, Intel (Windows)
               • OpenGL → Fallback (Intel iGPU, ältere HW)
               → Eine Codebase, alle GPU-Hersteller
3D-Modelle:     Pure-Rust Prozedurale 1:1-CAD-Geometrie (keine .glb-Dateien)
               • Direkt im Speicher erzeugt (< 100ms Bootzeit, Lazy-VRAM-Cache)
               • Konvention: Rechtshändig, +Y oben, 1.0 Einheit = 1 Meter
                 (0.00254 = 2.54 mm Standard-Lochraster)
               • Interaktive schwarz/silberne Lochrasterplatine (Custom Cols x Rows,
                 512x512 Mipmap-Textur, 16x Anisotropie, jedes Loch 1-Klick-verdrahtbar)
               • 3D-AABB-Hitboxen für Bauteile, Boards & automatische Kabel-Umgehung
Code-Editor:    tree-sitter 0.27 (C/C++, MicroPython, Rust) + egui-Widget
Simulation:     Zweistufige Engine (event-driven, tick-based):
               • M1/M2: Deterministischer AST-Runtime-Interpreter (Arduino/C
                 & MicroPython API) + Netlist-Spannungs-/Konflikt-Solver
               • M3+: Optionales WASM-/Register-Emulations-Backend
Projektformat:  .tpcb (ZIP mit Deflate pure-Rust: manifest.json,
                 scene.json, code/*, optionale custom_assets/*)
Build & IDE:    Cargo Workspace + VS Code Tasks/Launch + build.ps1 / build.bat

───────────────────────────────────────────────────────────────
BOARD-IMPLEMENTIERUNG (Deklarativ, kein Code)
───────────────────────────────────────────────────────────────
Neues Board = 1 Ordner, kein Rust-Code:

assets/boards/
└── esp32-devkit-v1/
    ├── board.json      ← deklarative Definition
    └── model.glb       ← 3D-Modell (glTF 2.0 Binary)

board.json Schema (verbessert: inkl. Power/GND-Pins & explizitem Anchor-Key):
{
  "id": "esp32-devkit-v1",
  "name": "ESP32 DevKit V1",
  "vendor": "Espressif",
  "model": "model.glb",
  "pins": [
    { "id": 0,   "name": "GPIO0",  "kind": "gpio",   "anchor": "gpio0",  "functions": ["GPIO", "ADC2_CH1", "BOOT"], "bus": null },
    { "id": 2,   "name": "GPIO2",  "kind": "gpio",   "anchor": "gpio2",  "functions": ["GPIO", "ADC2_CH2", "LED_BUILTIN"], "bus": null },
    { "id": 21,  "name": "GPIO21", "kind": "gpio",   "anchor": "gpio21", "functions": ["GPIO", "I2C_SDA"], "bus": "I2C0_SDA" },
    { "id": 22,  "name": "GPIO22", "kind": "gpio",   "anchor": "gpio22", "functions": ["GPIO", "I2C_SCL"], "bus": "I2C0_SCL" },
    { "id": 100, "name": "3V3",    "kind": "power",  "anchor": "3v3",    "functions": ["3.3V_OUT"], "bus": null, "voltage": 3.3 },
    { "id": 101, "name": "VIN",    "kind": "power",  "anchor": "vin",    "functions": ["5V_VIN"],   "bus": null, "voltage": 5.0 },
    { "id": 102, "name": "GND",    "kind": "ground", "anchor": "gnd1",   "functions": ["GND"],      "bus": null, "voltage": 0.0 }
  ],
  "buses": [
    { "name": "I2C0", "protocol": "i2c", "pins": { "sda": 21, "scl": 22 } },
    { "name": "SPI0", "protocol": "spi", "pins": { "mosi": 23, "miso": 19, "sck": 18, "cs": 5 } }
  ],
  "power": { "logic_v": 3.3, "vin": 5.0, "max_ma": 500 },
  "anchors": {
    "gpio0":  { "pos": [-0.0127, 0.004,  0.01016], "normal": [0, 1, 0] },
    "gpio2":  { "pos": [-0.0127, 0.004,  0.00762], "normal": [0, 1, 0] },
    "gpio21": { "pos": [ 0.0127, 0.004, -0.00254], "normal": [0, 1, 0] },
    "gpio22": { "pos": [ 0.0127, 0.004, -0.00508], "normal": [0, 1, 0] },
    "3v3":    { "pos": [-0.0127, 0.004,  0.02286], "normal": [0, 1, 0] },
    "vin":    { "pos": [-0.0127, 0.004, -0.02286], "normal": [0, 1, 0] },
    "gnd1":   { "pos": [ 0.0127, 0.004,  0.02286], "normal": [0, 1, 0] }
  }
}

→ Board hinzufügen = Ordner kopieren, JSON ausfüllen, glb reinlegen.

───────────────────────────────────────────────────────────────
KOMPONENTEN-IMPLEMENTIERUNG (Deklarativ, kein Code)
───────────────────────────────────────────────────────────────
Neue Komponente = 1 Ordner, kein Rust-Code:

assets/components/
└── led-red/
    ├── comp.json       ← deklarative Definition
    └── model.glb       ← 3D-Modell (glTF 2.0 Binary)

comp.json Schema:
{
  "id": "led-red",
  "name": "LED Red (5mm)",
  "category": "led",
  "model": "model.glb",
  "pins": [
    { "id": "anode",   "name": "Anode (+)",   "role": "anode",   "anchor": "anode" },
    { "id": "cathode", "name": "Cathode (-)", "role": "cathode", "anchor": "cathode" }
  ],
  "sim": {
    "type": "led",
    "forward_voltage": 2.0,
    "forward_current_ma": 20.0,
    "color": [1.0, 0.15, 0.15],
    "glow_intensity": 1.0
  },
  "anchors": {
    "anode":   { "pos": [-0.00127, 0.001, 0.0], "normal": [0, 1, 0] },
    "cathode": { "pos": [ 0.00127, 0.001, 0.0], "normal": [0, 1, 0] }
  }
}

sim.type Varianten:
  "led" | "rgb_led" | "button" | "display" | "sensor" | "servo" |
  "resistor" | "capacitor" | "relay" | "motor" | "custom"

───────────────────────────────────────────────────────────────
PROJEKTFORMAT (.tpcb ZIP-SPEZIFIKATION)
───────────────────────────────────────────────────────────────
Eine `.tpcb`-Datei ist ein standardkonformes ZIP-Archiv:
project.tpcb
├── manifest.json       ← Format-Version, App-Version, Metadaten, Autor
├── scene.json          ← Board-ID, platzierte Komponenten (UUID, Pos, Rot),
│                          Kabel-Netlist (Endpoint A ↔ Endpoint B, Farbe),
│                          Kamera- & Simulationsparameter
├── code/
│   └── main.ino        ← Quellcode + Sprach-Metadaten (.ino / .py / .rs)
└── custom_assets/      ← Optionale eingebettete Custom-Boards/Komponenten

───────────────────────────────────────────────────────────────
UI-LAYOUT (Blender-Style, egui_dock)
───────────────────────────────────────────────────────────────
┌─────────────────────────────────────────────────────────────┐
│  Menu Bar + Transport Toolbar (Play, Step, Speed, Board)    │
├──────────────┬──────────────────────────┬───────────────────┤
│              │                          │                   │
│  Asset-Panel │      3D Viewport         │  Properties       │
│  (Baum,      │  (wgpu Offscreen-Target, │  (Pin-Infos,      │
│   Drag&Drop) │   Orbit/Pan/Zoom, Rays)  │   Parameter)      │
│              │                          │                   │
├──────────────┤                          ├───────────────────┤
│              │                          │                   │
│  Pin-Liste   │                          │  Serial Monitor   │
│  (frei/belegt│                          │  (Live-Logs)      │
│   /Konflikt) │                          │                   │
├──────────────┴──────────────────────────┴───────────────────┤
│  Code-Editor (Syntax-Highlight, Autocomplete) + Statusleiste │
└─────────────────────────────────────────────────────────────┘

• Alle Panels via egui_dock: drag, split, tab, hide, Layout-Reset
• Tastenkürzel:
  Space = Play/Pause | Esc = Deselect/Cancel Wire | F = Fokus Kamera
  G = Komponente bewegen | R = 45° Rotieren | X/Del = Löschen
  Ctrl+Z / Ctrl+Y = Undo/Redo | Ctrl+S / Ctrl+O = Speichern/Öffnen
• Theme: #1D1D1D (BG), #2D2D2D (Panels), #4772B3 (Akzent)

───────────────────────────────────────────────────────────────
KERNFUNKTIONEN
───────────────────────────────────────────────────────────────

1. 3D-BOARD-ANSICHT (wgpu)
   • Echtzeit-3D-Darstellung des MC inkl. PBR-Shading & Boden-Grid
   • Kamera: Orbit (RMB/MMB), Pan (Shift+RMB/MMB), Zoom (Scroll)
   • Ray-Casting: Präzise 3D-Strahl-Kugel/Box-Schnitte für Pins & Bauteile
   • Hover/Klick → Tooltip mit Pin-Nummer, Name, Funktion, Live-Spannung
   • Pin-Beschriftung als 3D-projiziertes Overlay (zuschaltbar)
   • Pin-Anchors aus board.json → exakte Klick- & Kabel-Startpunkte

2. KOMPONENTEN-BIBLIOTHEK
   • Drag & Drop (und Doppelklick) aus Seiten-Panel direkt in die 3D-Szene
   • Kategorien:
     - LEDs (Rot, Grün, RGB)
     - Taster / Schalter (interaktiv betätigbar)
     - Displays (OLED SSD1306)
     - Sensoren (DHT22)
     - Aktoren (Servo SG90, Relais 5V)
     - Passiv (Widerstand 220Ω)
   • Jede Komponente: 3D-Modell (.glb) + Pin-Def + Simulationslogik

3. PIN-VERWALTUNG & VERKABELUNG
   • Klick Pin A → Live-3D-Vorschau → Klick Pin B → 3D-Spline-Kabel
   • Konflikt-Erkennung (3V3-GND-Kurzschluss, Multi-Output-Treiber,
     I2C/SPI-Bus-Kollision, Input-Only-Pins)
   • Farbcodierung: frei (grün) / belegt (blau) / Konflikt (rot) / Power (orange)

4. CODE-EDITOR
   • tree-sitter: C/C++ (Arduino), MicroPython, Rust Syntax-Highlighting
   • Autocomplete für belegte Pin-Namen, Konstanten & MCU-Funktionen
   • Run-Button → Startet deterministische Simulation (ohne Cross-Compiler)
   • Serial-Monitor-Panel mit Zeitstempeln

5. SIMULATION-ENGINE
   • Echtzeit-Simulation (LED leuchtet proportional zu PWM/Strom,
     Taster schaltet GPIO-Inputs, Servo dreht auf Zielwinkel)
   • Zeitskala: 0.5× / 1× / 10× / 100× + Einzelschritt (Step)
   • Pin-Zustände live im 3D-Modell (HIGH = leuchtend)
   • Debug: Signalverfolgung (animierter Energiepuls auf aktiven Kabeln)

───────────────────────────────────────────────────────────────
ZUSÄTZLICHE FEATURES (Nice-to-Have)
───────────────────────────────────────────────────────────────
• BOM-Export (CSV/Markdown Stückliste)
• Schaltplan-Export (KiCad / SVG)
• Beispielprojekte (Blink, Button-Input, RGB-PWM)
• Multi-Board (z.B. ESP32 + Arduino in einer Szene)
• Theming (Hell/Dunkel, UI-Skalierung)
• Plugin-System (neue Boards/Komponenten per JSON + glTF)
• Cloud-Sync / Share-Link (optional)
• VR-Modus via OpenXR (optional)

───────────────────────────────────────────────────────────────
DESIGN-PRINZIPIEN
───────────────────────────────────────────────────────────────
• Power-User-first: Alles per Keybind, aber auch per UI
• Non-destructive: Undo/Redo (Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y)
• Responsive: 1280×720 bis 4K
• Performance: 60 FPS, < 100ms Latenz, GPU-Instancing / Zero-Copy Buffers
• Offline-fähig: Kein Internet nötig, alle Assets lokal
• Rust-idiomatisch: Typsichere IDs, klares Crate-Layering ohne Zyklen
• Deklarative Assets: Neue Boards/Komponenten ohne Rust-Recompile

───────────────────────────────────────────────────────────────
MEILENSTEINE
───────────────────────────────────────────────────────────────

MVP (M1):
  [x] Cargo Workspace + eframe 0.37 + egui_dock 0.22 + wgpu 30 Setup
  [x] Dock-Layout (Asset-Panel, Pin-Liste, 3D-Viewport, Properties,
      Serial-Monitor, Code-Editor + Statusleiste)
  [x] Board- & Komponenten-Loader (board.json / comp.json + .glb)
  [x] ESP32 DevKit V1 (+ Arduino Uno) als 3D-Modell laden & rendern
  [x] Pins per 3D-Klick selektierbar + Info-Panel + 3D-Kabel-Splines
  [x] LED & Bauteile per Drag&Drop platzieren, bewegen, verdrahten
  [x] Blink-Code im tree-sitter Editor, Run → LED blinkt live in 3D
  [x] Projekt speichern / laden (.tpcb ZIP-Format) + Undo/Redo

M2:
  [ ] Weitere Boards (STM32 Nucleo, RP2040 Pico im Detail)
  [ ] Erweiterte Komponenten-Bibliothek (7-Segment, HC-SR04, Stepper)
  [ ] Erweiterte elektrische Berechnung (Spannungsteiler, Stromlimit-Warnung)
  [ ] Konfigurierbare Keymaps & Layout-Persistenz

M3:
  [ ] Protokoll-Simulation auf Bitebene (I2C, SPI, UART Bus-Analyzer)
  [ ] Pixelgenaues Display-Framebuffer-Rendering (OLED SSD1306, LCD 16x2)
  [ ] WASM / Zyklusgenaues MCU-Backend
  [ ] Oszilloskop / Logic-Analyzer-Panel

M4:
  [ ] BOM-Export (CSV/Excel mit Händler-Teilenummern)
  [ ] Schaltplan-Export (KiCad / SVG)
  [ ] Plugin-Paketmanager
  [ ] Interaktive Schritt-für-Schritt-Tutorials

M5 (optional):
  [ ] Multi-Board-Vernetzung
  [ ] Cloud-Sync
  [ ] VR-Modus (OpenXR)

───────────────────────────────────────────────────────────────
AUFTEILUNG (m4r7dev / OnyVeX)
───────────────────────────────────────────────────────────────
  m4r7dev:  wgpu-Pipeline, 3D-Viewport, Kamera-System,
            glTF-Loader, Pin-Interaktion, Board-Loader
  OnyVeX:   egui-Layout, egui_dock-Integration,
            Komponenten-Bibliothek, Simulation-Engine,
            Code-Editor, Projekt-Format (.tpcb)

(Beide: Code-Review, Testing, Dokumentation)

───────────────────────────────────────────────────────────────
PROJEKTSTRUKTUR (Cargo Workspace & Tooling)
───────────────────────────────────────────────────────────────
tpcb/
├── Cargo.toml              (Workspace + zentrale Dependency-Versionen)
├── build.ps1               (PowerShell Build-/Run-/Test-Skript)
├── build.bat               (CMD Wrapper für Doppelklick / schnelles Bauen)
├── .vscode/
│   ├── extensions.json     (Empfohlene VS Code Extensions: rust-analyzer, lldb)
│   ├── settings.json       (Clippy on Save, Formatierung)
│   ├── tasks.json          (Ctrl+Shift+B Build, Run Debug/Release, Test)
│   └── launch.json         (F5 Debugging via CodeLLDB / MSVC)
├── crates/
│   ├── tpcb-core/          (Datenmodelle, JSON/GLB-Loader, GLB-Mesh-Builder,
│   │                        Netlist & Konflikt-Check, Projekt-I/O .tpcb, Undo)
│   ├── tpcb-render/        (wgpu 30 Pipeline, Offscreen-Target, Orbit-Kamera,
│   │                        glTF-Upload, Ray-Picking, 3D-Kabel-Splines)
│   ├── tpcb-sim/           (Tick-Engine, tree-sitter Arduino/Python-Runtime,
│   │                        Pin-Propagation, LED/Button/Servo-Logik, Serial)
│   ├── tpcb-editor/        (tree-sitter Syntax-Highlighter, Code-Editor-Widget,
│   │                        Pin-Autocomplete, Serial-Monitor-View)
│   ├── tpcb-ui/            (egui_dock Layout, Blender-Theme, Asset-Browser,
│   │                        Drag&Drop, Properties, Pin-Liste, Shortcuts)
│   └── tpcb-app/           (Binary Entry-Point, eframe Integration,
│                            Menüleiste, Datei-Dialoge, Beispielprojekte)
├── assets/
│   ├── boards/
│   │   ├── esp32-devkit-v1/
│   │   └── arduino-uno/
│   └── components/
│       ├── led-red/
│       ├── led-rgb/
│       ├── button/
│       ├── resistor-220/
│       ├── oled-ssd1306/
│       └── servo-sg90/
├── examples/
│   ├── blink.tpcb
│   └── button_led.tpcb
└── docs/
    └── ARCHITECTURE.md

───────────────────────────────────────────────────────────────
HAUPT-DEPENDENCIES (Harmonisiert & Kompatibel)
───────────────────────────────────────────────────────────────
[workspace.dependencies]
eframe = "0.37"
egui = "0.37"
egui-wgpu = "0.37"
egui_dock = { version = "0.22", features = ["serde"] }
wgpu = "30"
glam = "0.34"
bytemuck = { version = "1.25", features = ["derive"] }
gltf = "1.4"
tree-sitter = "0.27"
tree-sitter-c = "0.24"
tree-sitter-python = "0.25"
tree-sitter-rust = "0.24"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
zip = { version = "9", default-features = false, features = ["deflate-flate2-zlib-rs"] }
rfd = "0.18"
thiserror = "2"
anyhow = "1"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }

───────────────────────────────────────────────────────────────
BUILD & AUSFÜHRUNG
───────────────────────────────────────────────────────────────
• PowerShell:   .\build.ps1 run        (oder build | release | test | check | clean)
• CMD / Batch:  build.bat run          (oder Doppelklick auf build.bat)
• VS Code:      Ctrl+Shift+B zum Bauen | F5 zum Starten mit Debugger
• Cargo direkt: cargo run -p tpcb-app --release

───────────────────────────────────────────────────────────────
NOTIZEN
───────────────────────────────────────────────────────────────
• TPCB-Akronym-Kollision (TPC-B, Test Pin Carrier Board) ist
  akzeptiert – im Kontext "3D MCU Simulation" eindeutig
• Repo-Name: tpcb (klein, ohne Bindestrich)
• Display-Name in der App: "T-PCB"
• Tagline: "Test Printed Circuit Board – Simulate before you solder"

═══════════════════════════════════════════════════════════════

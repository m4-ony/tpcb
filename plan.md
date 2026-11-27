═══════════════════════════════════════════════════════════════
  T-PCB – Test Printed Circuit Board
  Projektplan v3 (FINAL)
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
Sprache:        Rust (stable, 2021 Edition)
UI:             egui + egui_dock
               • Immediate Mode → Rust-idiomatisch
               • egui_dock → Blender-Style Dockable Panels
               • Rendering via eframe + wgpu (gemeinsamer GPU-Pfad)
3D-Rendering:   wgpu (gfx-rs)
               • Vulkan → NVIDIA, AMD, Intel (Linux/Windows)
               • Metal  → Apple (macOS)
               • DX12   → NVIDIA, AMD, Intel (Windows)
               • OpenGL → Fallback (Intel iGPU, ältere HW)
               → Eine Codebase, alle GPU-Hersteller
3D-Modelle:     glTF/GLB, PBR-Materialien
Code-Editor:    tree-sitter (C/C++, Python, Rust) + egui-Widget
Simulation:     Eigene Engine (event-driven, tick-based)
Projektformat:  .tpcb (ZIP: JSON-Meta + glTF-Assets + Code)
Build:          Cargo, natives Binary (Windows/Linux/macOS)

───────────────────────────────────────────────────────────────
BOARD-IMPLEMENTIERUNG (Deklarativ, kein Code)
───────────────────────────────────────────────────────────────
Neues Board = 1 Ordner, kein Rust-Code:

assets/boards/
└── esp32-devkit-v1/
    ├── board.json      ← deklarative Definition
    └── model.glb       ← 3D-Modell

board.json Schema:
{
  "id": "esp32-devkit-v1",
  "name": "ESP32 DevKit V1",
  "vendor": "Espressif",
  "model": "model.glb",
  "pins": [
    { "id": 0,  "name": "GPIO0",  "functions": ["GPIO", "ADC1_CH6"], "bus": null },
    { "id": 1,  "name": "GPIO1",  "functions": ["GPIO", "ADC1_CH7"], "bus": null },
    { "id": 21, "name": "GPIO21", "functions": ["GPIO", "I2C_SDA"],  "bus": "I2C0_SDA" },
    { "id": 22, "name": "GPIO22", "functions": ["GPIO", "I2C_SCL"],  "bus": "I2C0_SCL" }
  ],
  "buses": [
    { "name": "I2C0", "sda": 21, "scl": 22 },
    { "name": "SPI0", "mosi": 23, "miso": 19, "sck": 18, "cs": 5 }
  ],
  "power": { "vin": 3.3, "max_ma": 500 },
  "anchors": {
    "gpio0": { "pos": [0.12, 0.0, 0.34], "normal": [0, 1, 0] },
    "gpio1": { "pos": [0.12, 0.0, 0.38], "normal": [0, 1, 0] }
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
    └── model.glb       ← 3D-Modell

comp.json Schema:
{
  "id": "led-red",
  "name": "LED Red",
  "category": "led",
  "model": "model.glb",
  "pins": [
    { "id": "anode",  "name": "+", "type": "input" },
    { "id": "cathode","name": "-", "type": "output" }
  ],
  "sim": {
    "type": "led",
    "forward_voltage": 2.0,
    "forward_current_ma": 20,
    "color": [1.0, 0.0, 0.0],
    "glow_intensity": 1.0
  },
  "anchors": {
    "anode":  { "pos": [0.0, 0.0, 0.005], "normal": [0, 0, 1] },
    "cathode":{ "pos": [0.0, 0.0, -0.005], "normal": [0, 0, -1] }
  }
}

sim.type Varianten:
  "led" | "button" | "display" | "sensor" | "servo" |
  "resistor" | "capacitor" | "relay" | "motor" | "custom"

───────────────────────────────────────────────────────────────
UI-LAYOUT (Blender-Style, egui_dock)
───────────────────────────────────────────────────────────────
┌─────────────────────────────────────────────────────────────┐
│  Menu Bar (File, Edit, View, Simulate, Help)                │
├──────────────┬──────────────────────────┬───────────────────┤
│              │                          │                   │
│  Asset-Panel │      3D Viewport         │  Properties       │
│  (Baum,      │  (wgpu, Orbit/Pan/Zoom) │  (Pin-Infos,      │
│   Drag&Drop) │                          │   Parameter)      │
│              │                          │                   │
├──────────────┤                          ├───────────────────┤
│              │                          │                   │
│  Pin-Liste   │                          │  Serial Monitor   │
│  (frei/belegt│                          │                   │
│   /Konflikt) │                          │                   │
├──────────────┴──────────────────────────┴───────────────────┤
│  Code-Editor (collapsible) + Statusleiste                    │
└─────────────────────────────────────────────────────────────┘

• Alle Panels via egui_dock: drag, split, tab, hide
• Tastenkürzel: Space=Play, Esc=Deselect, F=Fokus, G=Bewegen, R=Rotieren
• Theme: #1D1D1D (BG), #2D2D2D (Panels), #4772B3 (Akzent)

───────────────────────────────────────────────────────────────
KERNFUNKTIONEN
───────────────────────────────────────────────────────────────

1. 3D-BOARD-ANSICHT (wgpu)
   • Hochdetaillierte 3D-Darstellung des MC
   • Kamera: Orbit, Pan, Zoom (Maus + Keys, Blender-Style)
   • Hover/Klick → Tooltip mit Pin-Nummer, Name, Funktion
   • Pin-Beschriftung am 3D-Modell (Billboard-Text via SDF-Font)
   • Pin-Anchors aus board.json → exakte Klick-Ziele

2. KOMPONENTEN-BIBLIOTHEK
   • Drag & Drop aus Seiten-Panel in 3D-Szene
   • Kategorien:
     - LEDs (einfach, RGB, Matrix)
     - Taster / Schalter
     - Displays (OLED, LCD, 7-Segment)
     - Sensoren (DHT22, BME280, LDR, HC-SR04)
     - Aktoren (Relais, Servo, DC-Motor, Stepper)
     - Passiv (Widerstand, Kondensator, Induktion)
     - Spannungsquellen, Jumper
   • Jede Komponente: 3D-Modell + Pin-Def + Simulationslogik
   • Import: glTF/GLB + JSON (wie Board-System)

3. PIN-VERWALTUNG & VERKABELUNG
   • Klick Pin A → Klick Pin B → virtuelles Kabel (Spline)
   • Konflikt-Erkennung (I2C doppelt, ADC als Output, etc.)
   • Farbcodierung: frei (grün) / belegt (blau) / Konflikt (rot)
   • Bus-Ebenen (I2C, SPI, UART) als separate Schicht

4. CODE-EDITOR
   • tree-sitter: C/C++ (Arduino), MicroPython, Rust
   • Autocomplete für belegte Pin-Namen
   • Run-Button → Simulation (nicht echte Hardware)
   • Serial-Monitor-Panel (simulierter Output)

5. SIMULATION-ENGINE
   • Echtzeit-Simulation (LED leuchtet, Servo dreht, Display)
   • Zeitskala: 1× / 10× / 100× / Echtzeit
   • Pin-Zustände live im 3D-Modell (HIGH = leuchtend)
   • Debug: Signalverfolgung (Puls-Animation auf Kabeln)

───────────────────────────────────────────────────────────────
ZUSÄTZLICHE FEATURES (Nice-to-Have)
───────────────────────────────────────────────────────────────
• BOM-Export (CSV/Excel mit Bestell-Links)
• Schaltplan-Export (KiCad / SVG)
• Beispielprojekte (Blink, PWM, I2C-Display, Wetterstation)
• Multi-Board (z.B. ESP32 + Arduino in einer Szene)
• Theming (Hell/Dunkel, UI-Skalierung)
• Plugin-System (neue Boards/Komponenten per JSON + glTF)
• Cloud-Sync / Share-Link (optional)
• VR-Modus via OpenXR (optional)

───────────────────────────────────────────────────────────────
DESIGN-PRINZIPIEN
───────────────────────────────────────────────────────────────
• Power-User-first: Alles per Keybind, aber auch per UI
• Non-destructive: Undo/Redo (Ctrl+Z / Ctrl+Shift+Z)
• Responsive: 1280×720 bis 4K
• Performance: 60 FPS, < 100ms Latenz
• Offline-fähig: Kein Internet nötig
• Rust-idiomatisch: Zero-Copy, Borrowing, kein GC,
  keine versteckten Allokationen im Hot-Path
• Deklarative Assets: Neue Boards/Komponenten ohne Code

───────────────────────────────────────────────────────────────
MEILENSTEINE
───────────────────────────────────────────────────────────────

MVP (M1):
  [ ] Cargo Workspace + eframe + egui_dock + wgpu Setup
  [ ] Dock-Layout (4 Panels + Editor)
  [ ] Board-Loader (board.json + glb)
  [ ] ESP32 DevKit V1 als 3D-Modell laden & rendern
  [ ] Pins per Klick selektierbar + Info-Panel
  [ ] LED per Drag&Drop platzieren, an Pin ziehen
  [ ] Blink-Code im Editor, Run → LED blinkt
  [ ] Projekt speichern / laden (.tpcb)

M2:
  [ ] Weitere Boards (STM32, Arduino Uno, RP2040)
  [ ] Vollständige Komponenten-Bibliothek
  [ ] Konflikt-Erkennung
  [ ] Serial-Monitor
  [ ] Undo/Redo

M3:
  [ ] Simulation-Engine (PWM, I2C, SPI, UART)
  [ ] Display-Rendering (OLED, LCD)
  [ ] Servo/Motor-Animation
  [ ] Zeitskala-Steuerung

M4:
  [ ] BOM-Export
  [ ] Schaltplan-Export
  [ ] Plugin-System
  [ ] Beispielprojekte / Tutorials

M5 (optional):
  [ ] Multi-Board
  [ ] Cloud-Sync
  [ ] VR-Modus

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
PROJEKTSTRUKTUR (Cargo Workspace)
───────────────────────────────────────────────────────────────
tpcb/
├── Cargo.toml              (Workspace)
├── crates/
│   ├── tpcb-core/          (Datenmodelle, Pin-Def, Bus-Logik,
│   │                        Board-Loader, Komponente-Loader,
│   │                        Projekt-I/O .tpcb)
│   ├── tpcb-render/        (wgpu, 3D-Viewport, Kamera,
│   │                        glTF, PBR, Billboards, Kabel-Splines)
│   ├── tpcb-ui/            (egui, egui_dock, Panels, Theme,
│   │                        Drag&Drop, Tastenkürzel)
│   ├── tpcb-sim/           (Simulation-Engine, Events, Ticks,
│   │                        Zeitskala, Debug)
│   ├── tpcb-editor/        (tree-sitter, Code-Editor,
│   │                        Autocomplete, Serial-Monitor)
│   └── tpcb-app/           (Main, Event-Loop, eframe-Entry,
│                            Projekt-Verwaltung)
├── assets/
│   ├── boards/
│   │   ├── esp32-devkit-v1/
│   │   │   ├── board.json
│   │   │   └── model.glb
│   │   ├── arduino-uno/
│   │   ├── stm32-nucleo/
│   │   └── rp2040-pico/
│   └── components/
│       ├── led-red/
│       ├── led-rgb/
│       ├── button/
│       ├── oled-ssd1306/
│       ├── dht22/
│       ├── servo-sg90/
│       └── relay-5v/
├── examples/
│   ├── blink/
│   ├── pwm/
│   └── i2c_display/
└── docs/
    └── ARCHITECTURE.md

───────────────────────────────────────────────────────────────
HAUPT-DEPENDENCIES
───────────────────────────────────────────────────────────────
[dependencies]
eframe = "0.37"
egui = "0.37"
egui_dock = "0.22"
wgpu = "29"
winit = "0.31"
gltf = "1.4"
tree-sitter = "0.24"
tree-sitter-c = "0.23"
tree-sitter-python = "0.23"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
zip = "2"
thiserror = "2"
tracing = "0.1"
anyhow = "1"

───────────────────────────────────────────────────────────────
NOTIZEN
───────────────────────────────────────────────────────────────
• TPCB-Akronym-Kollision (TPC-B, Test Pin Carrier Board) ist
  akzeptiert – im Kontext "3D MCU Simulation" seid ihr eindeutig
• Repo-Name: tpcb (klein, ohne Bindestrich)
• Display-Name in der App: "T-PCB"
• Tagline: "Test Printed Circuit Board – Simulate before you solder"

═══════════════════════════════════════════════════════════════   
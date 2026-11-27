# T-PCB Architektur-Dokumentation

## 1. Crate-Abhängigkeitsgraph

```text
tpcb-app (Binary, eframe Lifecycle, Datei-Dialoge, Beispielprojekte)
 └──► tpcb-ui (egui_dock Layout, Blender-Theme, Drag&Drop, Shortcuts)
       ├──► tpcb-render (wgpu 30 Pipeline, Offscreen-Target, glTF, Ray-Picking)
       ├──► tpcb-editor (tree-sitter Highlighting, Code-Editor, Serial-UI)
       ├──► tpcb-sim    (Tick-Runtime, Arduino/MicroPython AST-Runner, Netlist-Solver)
       └──► tpcb-core   (Schemas, Asset-Registry, GLB-Builder, .tpcb ZIP, UndoStack)
```

Alle Crates sind zyklenfrei geschichtet und teilen sich zentrale Dependency-Versionen über `[workspace.dependencies]` im Root-`Cargo.toml`.

## 2. Gemeinsamer GPU-Pfad (`eframe` + `egui-wgpu` + `wgpu 30`)

Anstatt einen zweiten Fenster-Surface-Kontext zu öffnen, nutzt `tpcb-render::ViewportRenderer` dieselbe `wgpu::Device`- und `wgpu::Queue`-Instanz aus `eframe::egui_wgpu::RenderState`:
1. Die 3D-Szene wird pro Frame in eine eigene Offscreen-Textur (`Rgba8Unorm` + `Depth32Float`) in exakt der physischen Pixelauflösung des `3D Viewport`-Dock-Tabs gerendert.
2. Die Farbtextur wird über `Renderer::register_native_texture` als `egui::TextureId` registriert und verlustfrei im Dock-Panel gezeichnet.
3. Mauskoordinaten innerhalb des Panels werden in normalisierte UVs (`0..1`) umgerechnet und über die inverse View-Projection-Matrix (`OrbitCamera::screen_to_ray`) für präzises 3D-Ray-Picking gegen Pin-Anchors und Bauteil-Bounding-Boxen verwendet.

## 3. Deklaratives Board- & Komponenten-System

Neue Hardware erfordert keinen Rust-Code:
- **Board**: Ordner unter `assets/boards/<board-id>/` mit `board.json` und `model.glb`.
- **Komponente**: Ordner unter `assets/components/<comp-id>/` mit `comp.json` und `model.glb`.
- **Maßstab**: glTF-Standard (`1.0` = `1 Meter`, `+Y` nach oben, `0.00254` = `2.54 mm` Pin-Raster).

Beim ersten Start erzeugt `tpcb_core::ensure_default_assets` automatisch fehlende Standard-Assets inkl. standardkonformer binärer glTF-2.0-Modelle (`.glb`), sodass das Repository sofort lauffähig ist und beliebige eigene `.glb`-Exporte aus Blender oder KiCad direkt übernommen werden können.

## 4. Simulations-Pipeline

1. **Quellcode-Analyse**: `tpcb-sim` parst Arduino-C/C++-Sketches (`setup()`, `loop()`) bzw. MicroPython-Skripte über `tree-sitter` in kompakte Statements.
2. **Nicht-blockierender Tick-Scheduler**: `delay(ms)` blockiert niemals den UI-Thread, sondern setzt einen Simulations-Timer (`sleep_remaining_ms`), der proportional zu `dt * time_scale` abgebaut wird.
3. **Elektrischer Netlist-Solver**: Berechnet pro Simulationsschritt die Potenziale über alle 3D-Kabel, Widerstände und geschlossenen Taster, erkennt Kurzschlüsse (`3V3` ↔ `GND`, Multi-GPIO-Treiber) und aktualisiert Helligkeit/Farbe von LEDs sowie Zielwinkel von Servos.

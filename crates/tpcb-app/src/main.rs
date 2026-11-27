use std::path::{Path, PathBuf};
use eframe::egui::{self, Color32, Key, RichText};
use tracing::info;

use tpcb_core::{AssetRegistry, Project, SceneState, UndoStack, analyze_pins};
use tpcb_render::ViewportRenderer;
use tpcb_sim::SimEngine;
use tpcb_ui::{WorkspaceUi, apply_blender_theme};

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tpcb=debug".into()),
        )
        .init();

    let workspace_root = locate_workspace_root();
    let assets_dir = workspace_root.join("assets");
    let examples_dir = workspace_root.join("examples");

    let registry = AssetRegistry::load_or_init(&assets_dir)
        .expect("Fehler beim Initialisieren der deklarativen Board-/Komponenten-Assets");

    ensure_example_projects(&examples_dir);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("T-PCB – Test Printed Circuit Board (Simulate before you solder)")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1024.0, 640.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    info!("Launching T-PCB Desktop Application...");
    eframe::run_native(
        "T-PCB",
        native_options,
        Box::new(move |cc| Ok(Box::new(TpcbApp::new(cc, registry, examples_dir)))),
    )
}

fn locate_workspace_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("Cargo.toml").exists() {
        return cwd;
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut anc = exe.parent();
        while let Some(dir) = anc {
            if dir.join("Cargo.toml").exists() || dir.join("assets").exists() {
                return dir.to_path_buf();
            }
            anc = dir.parent();
        }
    }
    cwd
}

fn ensure_example_projects(examples_dir: &Path) {
    let _ = std::fs::create_dir_all(examples_dir);
    let blink_path = examples_dir.join("blink.tpcb");
    if !blink_path.exists() {
        let _ = Project::starter_blink().save_to_file(&blink_path);
    }
    let btn_path = examples_dir.join("button_led.tpcb");
    if !btn_path.exists() {
        let _ = Project::starter_button_led().save_to_file(&btn_path);
    }
    let rgb_path = examples_dir.join("rgb_servo_pwm.tpcb");
    if !rgb_path.exists() {
        let _ = Project::starter_rgb_pwm().save_to_file(&rgb_path);
    }
}

struct TpcbApp {
    registry: AssetRegistry,
    examples_dir: PathBuf,
    project: Project,
    current_file: Option<PathBuf>,
    sim: SimEngine,
    undo_stack: UndoStack<SceneState>,
    workspace_ui: WorkspaceUi,
    viewport_renderer: Option<ViewportRenderer>,
    show_about: bool,
    fps_smoothed: f32,
}

impl TpcbApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        registry: AssetRegistry,
        examples_dir: PathBuf,
    ) -> Self {
        apply_blender_theme(&cc.egui_ctx);

        let viewport_renderer = cc
            .wgpu_render_state
            .as_ref()
            .map(|rs| ViewportRenderer::new(rs, &registry));

        let project = Project::starter_blink();
        let mut sim = SimEngine::new();
        sim.reset(&project, &registry);

        Self {
            registry,
            examples_dir,
            project,
            current_file: None,
            sim,
            undo_stack: UndoStack::default(),
            workspace_ui: WorkspaceUi::default(),
            viewport_renderer,
            show_about: false,
            fps_smoothed: 60.0,
        }
    }

    fn load_project_instance(&mut self, proj: Project, path: Option<PathBuf>) {
        self.project = proj;
        self.current_file = path;
        self.undo_stack.clear();
        self.workspace_ui.clear_selection();
        self.sim.reset(&self.project, &self.registry);
    }

    fn action_open_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("T-PCB Project", &["tpcb"])
            .set_directory(&self.examples_dir)
            .pick_file()
        {
            match Project::load_from_file(&path) {
                Ok(proj) => {
                    let display = path.display().to_string();
                    self.load_project_instance(proj, Some(path));
                    self.workspace_ui.status_message = format!("Projekt geladen: {display}");
                }
                Err(e) => {
                    self.workspace_ui.status_message = format!("Fehler beim Laden: {e}");
                }
            }
        }
    }

    fn action_save_file(&mut self, save_as: bool) {
        let target = if !save_as && let Some(existing) = self.current_file.clone() {
            Some(existing)
        } else {
            rfd::FileDialog::new()
                .add_filter("T-PCB Project", &["tpcb"])
                .set_file_name("project.tpcb")
                .save_file()
        };

        if let Some(path) = target {
            match self.project.save_to_file(&path) {
                Ok(()) => {
                    self.workspace_ui.status_message =
                        format!("Gespeichert unter: {}", path.display());
                    self.current_file = Some(path);
                }
                Err(e) => {
                    self.workspace_ui.status_message = format!("Fehler beim Speichern: {e}");
                }
            }
        }
    }

    fn action_export_bom(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("CSV Stückliste (BOM)", &["csv"])
            .set_file_name("bom.csv")
            .save_file()
        {
            let csv = self.project.export_bom_csv(&self.registry);
            match std::fs::write(&path, csv) {
                Ok(()) => {
                    self.workspace_ui.status_message =
                        format!("BOM exportiert: {}", path.display());
                }
                Err(e) => {
                    self.workspace_ui.status_message = format!("BOM-Export fehlgeschlagen: {e}");
                }
            }
        }
    }
}

impl eframe::App for TpcbApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Update smoothed FPS & advance simulation tick
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0005, 0.1);
        let inst_fps = (1.0 / dt).clamp(1.0, 240.0);
        self.fps_smoothed = self.fps_smoothed * 0.92 + inst_fps * 0.08;

        self.sim.update(dt, &self.project, &self.registry);

        // File Ctrl+S / Ctrl+O shortcuts
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::S)) {
            self.action_save_file(false);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::O)) {
            self.action_open_file();
        }

        self.workspace_ui.handle_global_shortcuts(
            &ctx,
            &mut self.project,
            &self.registry,
            &mut self.sim,
            &mut self.undo_stack,
        );

        // Keep continuous 60 FPS repaint active while simulating or interacting
        if self.sim.running || self.workspace_ui.pending_wire_start.is_some() {
            ctx.request_repaint();
        }

        // 1. Top Menu & Transport Toolbar
        egui::Panel::top("tpcb_top_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.label(
                    RichText::new("⚡ T-PCB")
                        .strong()
                        .color(Color32::from_rgb(120, 175, 255)),
                );
                ui.separator();

                ui.menu_button("File", |ui| {
                    if ui.button("🆕 Neues leeres Projekt").clicked() {
                        self.load_project_instance(Project::default(), None);
                        ui.close();
                    }
                    if ui.button("📂 Projekt öffnen... (Ctrl+O)").clicked() {
                        self.action_open_file();
                        ui.close();
                    }
                    if ui.button("💾 Speichern (Ctrl+S)").clicked() {
                        self.action_save_file(false);
                        ui.close();
                    }
                    if ui.button("💾 Speichern unter...").clicked() {
                        self.action_save_file(true);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("📊 Stückliste (BOM) als CSV exportieren...").clicked() {
                        self.action_export_bom();
                        ui.close();
                    }
                });

                ui.menu_button("Edit", |ui| {
                    if ui
                        .add_enabled(
                            self.undo_stack.can_undo(),
                            egui::Button::new("↩ Undo (Ctrl+Z)"),
                        )
                        .clicked()
                        && let Some(prev) = self.undo_stack.undo(&self.project.scene)
                    {
                        self.project.scene = prev;
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.undo_stack.can_redo(),
                            egui::Button::new("↪ Redo (Ctrl+Y)"),
                        )
                        .clicked()
                        && let Some(next) = self.undo_stack.redo(&self.project.scene)
                    {
                        self.project.scene = next;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("🧹 Alle Kabel entfernen").clicked() {
                        self.undo_stack.push(self.project.scene.clone());
                        self.project.scene.wires.clear();
                        ui.close();
                    }
                });

                ui.menu_button("View", |ui| {
                    if ui.button("🎯 Kamera zurücksetzen (F)").clicked() {
                        self.workspace_ui.camera.reset_isometric();
                        ui.close();
                    }
                    if ui.button("📐 Dock-Layout wiederherstellen").clicked() {
                        self.workspace_ui.reset_layout();
                        ui.close();
                    }
                    ui.checkbox(&mut self.workspace_ui.show_pin_labels, "3D Pin-Beschriftung");
                });

                ui.menu_button("Simulate", |ui| {
                    let lbl = if self.sim.running {
                        "⏸ Pause (Space)"
                    } else {
                        "▶ Start (Space)"
                    };
                    if ui.button(lbl).clicked() {
                        self.sim.toggle_play(&self.project, &self.registry);
                        ui.close();
                    }
                    if ui.button("⏭ Einzelschritt").clicked() {
                        self.sim.step_once(&self.project, &self.registry);
                        ui.close();
                    }
                    if ui.button("⏹ Zurücksetzen").clicked() {
                        self.sim.reset(&self.project, &self.registry);
                        ui.close();
                    }
                });

                ui.menu_button("Examples", |ui| {
                    if ui.button("💡 1. ESP32 Blink Starter").clicked() {
                        self.load_project_instance(Project::starter_blink(), None);
                        ui.close();
                    }
                    if ui.button("🔘 2. Taster + LED (Digital Input)").clicked() {
                        self.load_project_instance(Project::starter_button_led(), None);
                        ui.close();
                    }
                    if ui.button("🌈 3. RGB-LED PWM + Servo SG90").clicked() {
                        self.load_project_instance(Project::starter_rgb_pwm(), None);
                        ui.close();
                    }
                });

                ui.menu_button("Help", |ui| {
                    if ui.button("ℹ Über T-PCB & Shortcuts").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                });

                ui.separator();

                // Inline Transport Controls
                let play_txt = if self.sim.running { "⏸ Pause" } else { "▶ Play" };
                if ui.button(RichText::new(play_txt).strong()).clicked() {
                    if !self.sim.running && self.sim.sim_time_ms == 0.0 {
                        self.sim.reset(&self.project, &self.registry);
                    }
                    self.sim.toggle_play(&self.project, &self.registry);
                }
                if ui.button("⏹").on_hover_text("Reset Simulation").clicked() {
                    self.sim.reset(&self.project, &self.registry);
                }

                ui.label("Speed:");
                for spd in [0.5_f32, 1.0, 10.0, 100.0] {
                    let active = (self.sim.time_scale - spd).abs() < 0.01;
                    if ui.selectable_label(active, format!("{spd}×")).clicked() {
                        self.sim.time_scale = spd;
                    }
                }
            });
        });

        // 2. Bottom Status Bar
        let analysis = analyze_pins(&self.project, &self.registry);
        egui::Panel::bottom("tpcb_status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.workspace_ui.status_message);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{:.0} FPS ({:.1} ms)",
                            self.fps_smoothed,
                            1000.0 / self.fps_smoothed.max(1.0)
                        ))
                        .monospace()
                        .color(Color32::from_rgb(135, 210, 150)),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Sim: {:.2} s", self.sim.sim_time_ms / 1000.0))
                            .monospace(),
                    );
                    ui.separator();
                    if analysis.conflicts.is_empty() {
                        ui.colored_label(Color32::from_rgb(90, 210, 120), "✔ Keine Pin-Konflikte");
                    } else {
                        ui.colored_label(
                            Color32::from_rgb(245, 85, 85),
                            format!("⚠ {} Konflikt(e)", analysis.conflicts.len()),
                        );
                    }
                });
            });
        });

        // 3. Central Dockable Workspace
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                self.workspace_ui.show(
                    ui,
                    frame.wgpu_render_state(),
                    self.viewport_renderer.as_mut(),
                    &mut self.project,
                    &self.registry,
                    &mut self.sim,
                    &mut self.undo_stack,
                );
            });

        // Optional About & Shortcuts modal
        if self.show_about {
            egui::Window::new("Über T-PCB")
                .collapsible(false)
                .resizable(false)
                .open(&mut self.show_about)
                .show(&ctx, |ui| {
                    ui.heading("T-PCB – Test Printed Circuit Board");
                    ui.label("Simulate before you solder • Team: m4r7dev & OnyVeX");
                    ui.separator();
                    ui.strong("Tastenkürzel (Blender-Style):");
                    ui.monospace("Space        Simulation Start / Pause");
                    ui.monospace("RMB / MMB    3D-Kamera Orbit");
                    ui.monospace("Shift + RMB  3D-Kamera Pan");
                    ui.monospace("Mausrad      Zoom");
                    ui.monospace("F            Fokus auf Auswahl / Board");
                    ui.monospace("G            Ausgewähltes Bauteil bewegen");
                    ui.monospace("R            Ausgewähltes Bauteil um 45° drehen");
                    ui.monospace("X / Entf     Bauteil oder Kabel löschen");
                    ui.monospace("Ctrl+Z / Y   Undo / Redo");
                    ui.monospace("Ctrl+S / O   Projekt (.tpcb) speichern / öffnen");
                });
        }
    }
}

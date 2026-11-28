use std::path::{Path, PathBuf};
use eframe::egui::{self, Color32, Key, RichText};
use tracing::info;

use tpcb_core::{AssetRegistry, Project, SceneState, UndoStack, analyze_pins};
use tpcb_render::ViewportRenderer;
use tpcb_sim::SimEngine;
use tpcb_ui::{DockTab, WorkspaceUi, apply_blender_theme};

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
        .expect("Failed to initialize declarative board/component registry");

    ensure_example_projects(&examples_dir);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("T-PCB // 3D MCU EDA & Circuit Simulator")
            .with_inner_size([1520.0, 940.0])
            .with_min_inner_size([1024.0, 640.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    info!("Launching T-PCB");
    eframe::run_native(
        "T-PCB",
        native_options,
        Box::new(move |cc| Ok(Box::new(TpcbApp::new(cc, registry, assets_dir, examples_dir)))),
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
    for (name, builder) in [
        ("blink.tpcb", Project::starter_blink as fn() -> Project),
        ("button_led.tpcb", Project::starter_button_led as fn() -> Project),
        ("rgb_servo_pwm.tpcb", Project::starter_rgb_pwm as fn() -> Project),
    ] {
        let path = examples_dir.join(name);
        if !path.exists() {
            let _ = builder().save_to_file(&path);
        }
    }
}

struct TpcbApp {
    registry: AssetRegistry,
    assets_dir: PathBuf,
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
        assets_dir: PathBuf,
        examples_dir: PathBuf,
    ) -> Self {
        apply_blender_theme(&cc.egui_ctx);

        let viewport_renderer = cc.wgpu_render_state.as_ref().map(ViewportRenderer::new);

        let project = Project::starter_blink();
        let mut sim = SimEngine::new();
        sim.reset(&project, &registry);

        Self {
            registry,
            assets_dir,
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

    fn action_import_custom_board_glb(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("glTF 2.0 Binary (.glb)", &["glb"])
            .pick_file()
        {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let bid = self.project.scene.board_id.clone();
                    if let Err(e) = self.registry.install_board_glb(&self.assets_dir, &bid, bytes) {
                        self.workspace_ui.status_message = format!("GLB IMPORT ERR: {e}");
                        return;
                    }
                    if let Some(vp) = &mut self.viewport_renderer {
                        vp.invalidate_board_cache(&bid);
                    }
                    self.workspace_ui.status_message = format!("INSTALLED CUSTOM .GLB FOR {bid}");
                }
                Err(e) => {
                    self.workspace_ui.status_message = format!("READ ERR: {e}");
                }
            }
        }
    }

    fn load_project_instance(&mut self, proj: Project, path: Option<PathBuf>) {
        self.project = proj;
        self.current_file = path;
        self.undo_stack.clear();
        self.workspace_ui.clear_selection();
        self.sim.reset(&self.project, &self.registry);
    }

    fn switch_board(&mut self, board_id: &str) {
        if self.project.scene.board_id == board_id {
            return;
        }
        self.undo_stack.push(self.project.scene.clone());
        self.project.scene.board_id = board_id.to_string();
        self.project.scene.wires.clear();
        self.workspace_ui.clear_selection();
        self.sim.reset(&self.project, &self.registry);
        self.workspace_ui.status_message = format!("Switched board to {board_id}.");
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
                    self.workspace_ui.status_message = format!("Loaded: {display}");
                }
                Err(e) => {
                    self.workspace_ui.status_message = format!("Load error: {e}");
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
                    self.workspace_ui.status_message = format!("Saved: {}", path.display());
                    self.current_file = Some(path);
                }
                Err(e) => {
                    self.workspace_ui.status_message = format!("Save error: {e}");
                }
            }
        }
    }

    fn action_export_bom(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("CSV BOM", &["csv"])
            .set_file_name("bom.csv")
            .save_file()
        {
            let csv = self.project.export_bom_csv(&self.registry);
            match std::fs::write(&path, csv) {
                Ok(()) => self.workspace_ui.status_message = format!("BOM exported: {}", path.display()),
                Err(e) => self.workspace_ui.status_message = format!("BOM export error: {e}"),
            }
        }
    }
}

impl eframe::App for TpcbApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        let dt = ctx.input(|i| i.stable_dt).clamp(0.0005, 0.1);
        let inst_fps = (1.0 / dt).clamp(1.0, 240.0);
        self.fps_smoothed = self.fps_smoothed * 0.92 + inst_fps * 0.08;

        self.sim.update(dt, &self.project, &self.registry);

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

        if self.sim.running
            || self.workspace_ui.pending_wire_start.is_some()
            || self.workspace_ui.pending_trace_start.is_some()
        {
            ctx.request_repaint();
        }

        let analysis = analyze_pins(&self.project, &self.registry);

        // 1. Redesigned Unified Top Command Bar
        egui::Panel::top("tpcb_command_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.label(
                    RichText::new("T-PCB")
                        .strong()
                        .color(Color32::from_rgb(120, 175, 255)),
                );
                ui.separator();

                ui.menu_button("Project", |ui| {
                    if ui.button("New Empty Project").clicked() {
                        self.load_project_instance(Project::default(), None);
                        ui.close();
                    }
                    if ui.button("Open... (Ctrl+O)").clicked() {
                        self.action_open_file();
                        ui.close();
                    }
                    if ui.button("Save (Ctrl+S)").clicked() {
                        self.action_save_file(false);
                        ui.close();
                    }
                    if ui.button("Save As...").clicked() {
                        self.action_save_file(true);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Export BOM (CSV)...").clicked() {
                        self.action_export_bom();
                        ui.close();
                    }
                });

                ui.menu_button("Edit", |ui| {
                    if ui.add_enabled(self.undo_stack.can_undo(), egui::Button::new("Undo (Ctrl+Z)")).clicked()
                        && let Some(prev) = self.undo_stack.undo(&self.project.scene)
                    {
                        self.project.scene = prev;
                        ui.close();
                    }
                    if ui.add_enabled(self.undo_stack.can_redo(), egui::Button::new("Redo (Ctrl+Y)")).clicked()
                        && let Some(next) = self.undo_stack.redo(&self.project.scene)
                    {
                        self.project.scene = next;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Clear All Wires").clicked() {
                        self.undo_stack.push(self.project.scene.clone());
                        self.project.scene.wires.clear();
                        ui.close();
                    }
                });

                ui.menu_button("Board", |ui| {
                    let ids: Vec<(String, String)> = self
                        .registry
                        .boards
                        .values()
                        .map(|b| (b.id.clone(), b.name.clone()))
                        .collect();
                    for (bid, bname) in ids {
                        let active = self.project.scene.board_id == bid;
                        if ui.selectable_label(active, bname).clicked() {
                            self.switch_board(&bid);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Import Custom .glb for Active Board...").clicked() {
                        self.action_import_custom_board_glb();
                        ui.close();
                    }
                });

                ui.menu_button("Perfboard", |ui| {
                    ui.label(RichText::new("Custom Perfboard Size (2.54mm)").strong());
                    ui.horizontal(|ui| {
                        ui.label("Cols:");
                        ui.add(egui::DragValue::new(&mut self.project.scene.perfboard_cols).range(20..=100));
                        ui.label("Rows:");
                        ui.add(egui::DragValue::new(&mut self.project.scene.perfboard_rows).range(16..=80));
                    });
                    ui.separator();
                    for (label, c, r) in [
                        ("Compact (30 x 20)", 30, 20),
                        ("Standard (50 x 36)", 50, 36),
                        ("Large (70 x 50)", 70, 50),
                        ("XL (90 x 64)", 90, 64),
                    ] {
                        if ui.button(label).clicked() {
                            self.project.scene.perfboard_cols = c;
                            self.project.scene.perfboard_rows = r;
                            ui.close();
                        }
                    }
                });

                ui.menu_button("View", |ui| {
                    if ui.button("Reset Camera (F)").clicked() {
                        self.workspace_ui.camera.reset_isometric();
                        ui.close();
                    }
                    if ui.button("Reset Dock Layout").clicked() {
                        self.workspace_ui.reset_layout();
                        ui.close();
                    }
                    ui.separator();
                    ui.label(RichText::new("Panels (Insert / Toggle)").small().weak());
                    for tab in DockTab::ALL {
                        let mut open = self.workspace_ui.has_tab(tab);
                        if ui.checkbox(&mut open, tab.title()).changed() {
                            if open {
                                self.workspace_ui.insert_tab(tab);
                            } else {
                                self.workspace_ui.remove_tab(tab);
                            }
                        }
                    }
                    ui.separator();
                    ui.checkbox(
                        &mut self.workspace_ui.bottom_viewport_open,
                        "Underside 3D Window",
                    );
                    ui.checkbox(&mut self.workspace_ui.show_pin_labels, "3D Pin Labels");
                    ui.checkbox(&mut self.workspace_ui.show_hitboxes, "3D Hitboxes");
                });

                ui.menu_button("Examples", |ui| {
                    if ui.button("1. ESP32 Blink").clicked() {
                        self.load_project_instance(Project::starter_blink(), None);
                        ui.close();
                    }
                    if ui.button("2. Button + LED").clicked() {
                        self.load_project_instance(Project::starter_button_led(), None);
                        ui.close();
                    }
                    if ui.button("3. RGB LED + Servo PWM").clicked() {
                        self.load_project_instance(Project::starter_rgb_pwm(), None);
                        ui.close();
                    }
                });

                ui.menu_button("Help", |ui| {
                    if ui.button("Shortcuts & About").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                });

                ui.separator();

                // Inline Transport Controls
                let run_btn = egui::Button::new(
                    RichText::new(if self.sim.running { "Pause" } else { "Run" })
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(if self.sim.running {
                    Color32::from_rgb(185, 110, 32)
                } else {
                    Color32::from_rgb(46, 128, 72)
                });
                if ui.add(run_btn).clicked() {
                    if !self.sim.running && self.sim.sim_time_ms == 0.0 {
                        self.sim.reset(&self.project, &self.registry);
                    }
                    self.sim.toggle_play(&self.project, &self.registry);
                }
                if ui.button("Step").clicked() {
                    self.sim.step_once(&self.project, &self.registry);
                }
                if ui.button("Reset").clicked() {
                    self.sim.reset(&self.project, &self.registry);
                }

                ui.separator();
                for spd in [0.5_f32, 1.0, 10.0, 100.0] {
                    let active = (self.sim.time_scale - spd).abs() < 0.01;
                    if ui.selectable_label(active, format!("{spd}x")).clicked() {
                        self.sim.time_scale = spd;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if analysis.conflicts.is_empty() {
                        ui.colored_label(Color32::from_rgb(90, 210, 120), "0 Conflicts");
                    } else {
                        ui.colored_label(
                            Color32::from_rgb(245, 85, 85),
                            format!("{} Conflict(s)", analysis.conflicts.len()),
                        );
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "Perfboard {}x{}",
                            self.project.scene.perfboard_cols, self.project.scene.perfboard_rows
                        ))
                        .monospace()
                        .small(),
                    );
                });
            });
        });

        // 2. Compact Status Bar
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
                    ui.label(RichText::new(format!("t = {:.2} s", self.sim.sim_time_ms / 1000.0)).monospace());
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

        if self.show_about {
            egui::Window::new("About T-PCB")
                .collapsible(false)
                .resizable(false)
                .open(&mut self.show_about)
                .show(&ctx, |ui| {
                    ui.heading("T-PCB - Test Printed Circuit Board");
                    ui.label("Pure-Rust Procedural CAD 3D MCU Simulator | Team: m4r7dev & OnyVeX");
                    ui.separator();
                    ui.strong("Keybindings:");
                    ui.monospace("V / U / W / T Select / Use / Wire / Solder mode");
                    ui.monospace("Space        Run / Pause simulation");
                    ui.monospace("RMB          Orbit 3D camera");
                    ui.monospace("MMB          Pan 3D camera");
                    ui.monospace("Scroll       Zoom");
                    ui.monospace("F            Focus camera");
                    ui.monospace("G / R / Del  Move / Rotate 90 deg / Delete (Select)");
                    ui.monospace("Ctrl+Z / Y   Undo / Redo");
                    ui.monospace("Ctrl+S / O   Save / Open .tpcb");
                });
        }
    }
}

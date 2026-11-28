pub mod theme;

use egui::{
    Align2, Color32, FontId, Id, Key, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use egui_wgpu::RenderState;
use glam::Vec3;
use serde::{Deserialize, Serialize};

use tpcb_core::{
    AssetRegistry, ComponentCategory, PinAnalysis, PinUsageStatus, Project, SceneState, SimType,
    UndoStack, WireEndpoint, analyze_pins,
};
use tpcb_editor::CodeEditorState;
use tpcb_render::{
    OrbitCamera, PERFBOARD_PITCH, PickTarget, SceneRenderParams, ViewportRenderer,
    can_place_component, can_place_wire_endpoint, pick_scene, ray_plane_y, snap_perfboard_hole,
    snap_perfboard_hole_coords,
};
use tpcb_sim::SimEngine;

pub use theme::apply_blender_theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockTab {
    Library,
    PinList,
    Viewport3D,
    Inspector,
    CodeEditor,
    SerialMonitor,
}

impl DockTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Library => "Library",
            Self::PinList => "Pins & Nets",
            Self::Viewport3D => "3D Workbench",
            Self::Inspector => "Inspector",
            Self::CodeEditor => "Code Editor",
            Self::SerialMonitor => "Serial Output",
        }
    }
}

/// Modern CAD layout: maximum central 3D Workbench, left Library + Pins, right Inspector,
/// bottom split Code Editor (68%) | Serial Output (32%).
pub fn create_default_dock_state() -> DockState<DockTab> {
    let mut dock = DockState::new(vec![DockTab::Viewport3D]);
    let surface = dock.main_surface_mut();

    let [main_row, bottom_row] =
        surface.split_below(NodeIndex::root(), 0.74, vec![DockTab::CodeEditor]);
    let [_editor, _serial] =
        surface.split_right(bottom_row, 0.68, vec![DockTab::SerialMonitor]);

    let [center_right, left_col] =
        surface.split_left(main_row, 0.19, vec![DockTab::Library]);
    let [_lib, _pins] =
        surface.split_below(left_col, 0.58, vec![DockTab::PinList]);

    let [_viewport, _inspector] =
        surface.split_right(center_right, 0.78, vec![DockTab::Inspector]);

    dock
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibraryMode {
    Components,
    Boards,
}

pub struct WorkspaceUi {
    pub dock_state: DockState<DockTab>,
    pub camera: OrbitCamera,
    pub editor: CodeEditorState,
    pub show_pin_labels: bool,
    pub show_hitboxes: bool,
    pub search_assets: String,
    library_mode: LibraryMode,
    category_filter: Option<ComponentCategory>,
    pub selected_component: Option<u64>,
    pub selected_board_pin: Option<u32>,
    pub selected_wire: Option<u64>,
    pub pending_wire_start: Option<WireEndpoint>,
    pub grab_mode_component: Option<u64>,
    pub hovered_target: Option<PickTarget>,
    pub dragging_comp_asset: Option<String>,
    pub wire_color_preset: [f32; 3],
    pub pulse_phase: f32,
    pub status_message: String,
}

impl Default for WorkspaceUi {
    fn default() -> Self {
        Self {
            dock_state: create_default_dock_state(),
            camera: OrbitCamera::default(),
            editor: CodeEditorState::default(),
            show_pin_labels: true,
            show_hitboxes: false,
            search_assets: String::new(),
            library_mode: LibraryMode::Components,
            category_filter: None,
            selected_component: None,
            selected_board_pin: None,
            selected_wire: None,
            pending_wire_start: None,
            grab_mode_component: None,
            hovered_target: None,
            dragging_comp_asset: None,
            wire_color_preset: [0.30, 0.68, 0.98],
            pulse_phase: 0.0,
            status_message: "Ready - click any pin or perfboard hole to route a wire, or press Space to run.".to_string(),
        }
    }
}

impl WorkspaceUi {
    pub fn reset_layout(&mut self) {
        self.dock_state = create_default_dock_state();
    }

    pub fn clear_selection(&mut self) {
        self.selected_component = None;
        self.selected_board_pin = None;
        self.selected_wire = None;
        self.pending_wire_start = None;
        self.grab_mode_component = None;
    }

    pub fn handle_global_shortcuts(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        registry: &AssetRegistry,
        sim: &mut SimEngine,
        undo_stack: &mut UndoStack<SceneState>,
    ) {
        let text_focused = ctx.egui_wants_keyboard_input();

        let undo_pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Z));
        let redo_pressed = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::Z)
                || i.consume_key(egui::Modifiers::COMMAND, Key::Y)
        });

        if !text_focused
            && undo_pressed
            && let Some(prev) = undo_stack.undo(&project.scene)
        {
            project.scene = prev;
            sim.solve_circuit(project, registry);
            self.status_message = "Undo applied.".to_string();
        }
        if !text_focused
            && redo_pressed
            && let Some(next) = undo_stack.redo(&project.scene)
        {
            project.scene = next;
            sim.solve_circuit(project, registry);
            self.status_message = "Redo applied.".to_string();
        }

        if text_focused {
            return;
        }

        ctx.input(|i| {
            if i.key_pressed(Key::Space) {
                sim.toggle_play(project, registry);
                self.status_message = if sim.running {
                    "Simulation running.".to_string()
                } else {
                    "Simulation paused.".to_string()
                };
            }
            if i.key_pressed(Key::Escape) {
                self.clear_selection();
                self.status_message = "Selection cleared.".to_string();
            }
            if i.key_pressed(Key::F) {
                if let Some(cid) = self.selected_component
                    && let Some(inst) = project.scene.components.iter().find(|c| c.instance_id == cid)
                {
                    self.camera.focus_on(Vec3::from_array(inst.position), 0.055);
                } else {
                    self.camera.focus_on(Vec3::new(0.0, 0.003, 0.0), 0.095);
                }
            }
            if i.key_pressed(Key::G)
                && let Some(cid) = self.selected_component
            {
                if self.grab_mode_component == Some(cid) {
                    self.grab_mode_component = None;
                } else {
                    undo_stack.push(project.scene.clone());
                    self.grab_mode_component = Some(cid);
                    self.status_message = "Move mode active (LMB to place, Esc to cancel).".to_string();
                }
            }
            if i.key_pressed(Key::R)
                && let Some(cid) = self.selected_component
                && let Some((comp_id, pos, next_rot, label)) = project
                    .scene
                    .components
                    .iter()
                    .find(|c| c.instance_id == cid)
                    .map(|c| {
                        (
                            c.comp_id.clone(),
                            c.position,
                            (c.rotation_deg + 90.0) % 360.0,
                            c.label.clone(),
                        )
                    })
            {
                if can_place_component(&comp_id, pos, next_rot, Some(cid), project, registry) {
                    undo_stack.push(project.scene.clone());
                    if let Some(inst) = project.scene.components.iter_mut().find(|c| c.instance_id == cid) {
                        inst.rotation_deg = next_rot;
                        self.status_message = format!("Rotated {label} to {next_rot:.0} deg.");
                    }
                } else {
                    self.status_message = "Rotation blocked by hitbox collision.".to_string();
                }
            }
            if (i.key_pressed(Key::Delete) || i.key_pressed(Key::X))
                && (self.selected_component.is_some() || self.selected_wire.is_some())
            {
                undo_stack.push(project.scene.clone());
                if let Some(cid) = self.selected_component.take() {
                    project.scene.remove_component(cid);
                    self.status_message = "Component deleted.".to_string();
                } else if let Some(wid) = self.selected_wire.take() {
                    project.scene.remove_wire(wid);
                    self.status_message = "Wire deleted.".to_string();
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        render_state: Option<&RenderState>,
        viewport_renderer: Option<&mut ViewportRenderer>,
        project: &mut Project,
        registry: &AssetRegistry,
        sim: &mut SimEngine,
        undo_stack: &mut UndoStack<SceneState>,
    ) {
        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.1);
        if sim.running {
            self.pulse_phase = (self.pulse_phase + dt * 1.35 * sim.time_scale.min(6.0)) % 1.0;
        } else {
            self.pulse_phase = (self.pulse_phase + dt * 0.45) % 1.0;
        }

        let pin_analysis = analyze_pins(project, registry);
        let dock_style = theme::build_dock_style(ui.style().as_ref());

        let mut dock_state = std::mem::replace(&mut self.dock_state, DockState::new(Vec::new()));
        {
            let mut viewer = TpcbTabViewer {
                ws: self,
                render_state,
                viewport_renderer,
                project,
                registry,
                sim,
                undo_stack,
                pin_analysis: &pin_analysis,
            };

            DockArea::new(&mut dock_state)
                .style(dock_style)
                .show_close_buttons(false)
                .show_inside(ui, &mut viewer);
        }
        self.dock_state = dock_state;

        if ui.input(|i| i.pointer.any_released()) {
            self.dragging_comp_asset = None;
        }
    }
}

struct TpcbTabViewer<'a> {
    ws: &'a mut WorkspaceUi,
    render_state: Option<&'a RenderState>,
    viewport_renderer: Option<&'a mut ViewportRenderer>,
    project: &'a mut Project,
    registry: &'a AssetRegistry,
    sim: &'a mut SimEngine,
    undo_stack: &'a mut UndoStack<SceneState>,
    pin_analysis: &'a PinAnalysis,
}

impl TabViewer for TpcbTabViewer<'_> {
    type Tab = DockTab;

    fn id(&mut self, tab: &mut Self::Tab) -> Id {
        Id::NULL.with(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match *tab {
            DockTab::Library => self.ui_library(ui),
            DockTab::PinList => self.ui_pin_list(ui),
            DockTab::Viewport3D => self.ui_viewport_3d(ui),
            DockTab::Inspector => self.ui_inspector(ui),
            DockTab::CodeEditor => self.ui_code_editor(ui),
            DockTab::SerialMonitor => self.ui_serial_monitor(ui),
        }
    }
}

impl TpcbTabViewer<'_> {
    fn ui_library(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.ws.library_mode, LibraryMode::Components, "Components");
            ui.selectable_value(&mut self.ws.library_mode, LibraryMode::Boards, "Boards (5)");
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.ws.search_assets)
                .hint_text("Search library...")
                .desired_width(f32::INFINITY),
        );

        let filter = self.ws.search_assets.to_lowercase();

        if self.ws.library_mode == LibraryMode::Boards {
            ui.separator();
            ScrollArea::vertical()
                .id_salt("lib_boards_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for board in self.registry.boards.values() {
                        if !filter.is_empty() && !board.name.to_lowercase().contains(&filter) {
                            continue;
                        }
                        let active = self.project.scene.board_id == board.id;
                        let frame_fill = if active { theme::ACCENT_BLUE } else { Color32::from_rgb(0x26, 0x26, 0x29) };
                        egui::Frame::NONE
                            .fill(frame_fill)
                            .corner_radius(4.0)
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let resp = ui.add(
                                    egui::Label::new(RichText::new(&board.name).strong())
                                        .sense(Sense::click()),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} | {:.1}V | {} pins",
                                        board.vendor,
                                        board.power.logic_v,
                                        board.pins.len()
                                    ))
                                    .small()
                                    .weak(),
                                );
                                if resp.clicked() && !active {
                                    self.undo_stack.push(self.project.scene.clone());
                                    self.project.scene.board_id = board.id.clone();
                                    self.project.scene.wires.clear();
                                    self.sim.reset(self.project, self.registry);
                                    self.ws.clear_selection();
                                    self.ws.status_message = format!("Active board: {}", board.name);
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
            return;
        }

        // Category filter chips
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.ws.category_filter.is_none(), "All").clicked() {
                self.ws.category_filter = None;
            }
            for cat in [
                ComponentCategory::Led,
                ComponentCategory::Switch,
                ComponentCategory::Display,
                ComponentCategory::Sensor,
                ComponentCategory::Actuator,
                ComponentCategory::Passive,
            ] {
                let sel = self.ws.category_filter == Some(cat);
                if ui.selectable_label(sel, cat.display_name()).clicked() {
                    self.ws.category_filter = Some(cat);
                }
            }
        });
        ui.separator();

        ScrollArea::vertical()
            .id_salt("lib_comps_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for comp in self.registry.components.values() {
                    if let Some(cat) = self.ws.category_filter
                        && comp.category != cat
                    {
                        continue;
                    }
                    if !filter.is_empty() && !comp.name.to_lowercase().contains(&filter) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let swatch = Color32::from_rgb(
                            (comp.sim.color[0] * 255.0) as u8,
                            (comp.sim.color[1] * 255.0) as u8,
                            (comp.sim.color[2] * 255.0) as u8,
                        );
                        draw_status_dot(ui, swatch);

                        let btn = ui.add(
                            egui::Button::new(&comp.name)
                                .min_size(Vec2::new(ui.available_width() - 28.0, 22.0))
                                .sense(Sense::click_and_drag()),
                        );
                        if btn.drag_started() {
                            self.ws.dragging_comp_asset = Some(comp.id.clone());
                        }
                        if btn.double_clicked() || ui.small_button("+").on_hover_text("Place on perfboard").clicked() {
                            if let Some(free_pos) = find_free_perfboard_slot(&comp.id, self.project, self.registry) {
                                self.undo_stack.push(self.project.scene.clone());
                                let id = self.project.scene.add_component(&comp.id, &comp.name, free_pos);
                                self.ws.selected_component = Some(id);
                                self.ws.status_message = format!("Placed {} (G = Move, R = Rotate).", comp.name);
                            } else {
                                self.ws.status_message = "No free perfboard space - increase perfboard size.".to_string();
                            }
                        }
                    });
                }
            });
    }

    fn ui_pin_list(&mut self, ui: &mut Ui) {
        if !self.pin_analysis.conflicts.is_empty() {
            for conflict in &self.pin_analysis.conflicts {
                ui.colored_label(theme::PIN_CONFLICT_RED, format!("[CONFLICT] {conflict}"));
            }
            ui.separator();
        }

        let Some(board) = self.registry.board(&self.project.scene.board_id) else {
            return;
        };

        ui.horizontal(|ui| {
            draw_status_dot(ui, theme::PIN_FREE_GREEN);
            ui.small("Free");
            draw_status_dot(ui, theme::PIN_USED_BLUE);
            ui.small("Used");
            draw_status_dot(ui, theme::PIN_CONFLICT_RED);
            ui.small("Conflict");
        });
        ui.separator();

        ScrollArea::vertical()
            .id_salt("pin_list_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for pin in &board.pins {
                    let status = self
                        .pin_analysis
                        .board_pins
                        .get(&pin.id)
                        .unwrap_or(&PinUsageStatus::Free);

                    let (dot_col, badge) = match status {
                        PinUsageStatus::Free => (theme::PIN_FREE_GREEN, "FREE"),
                        PinUsageStatus::Used(_) => (theme::PIN_USED_BLUE, "USED"),
                        PinUsageStatus::Power => (theme::PIN_POWER_ORANGE, "PWR"),
                        PinUsageStatus::Ground => (Color32::from_rgb(150, 155, 165), "GND"),
                        PinUsageStatus::Conflict(_) => (theme::PIN_CONFLICT_RED, "ERR"),
                    };

                    let sim_high = self.sim.pin_states.get(&pin.id).is_some_and(|s| s.level > 0.5);
                    let selected = self.ws.selected_board_pin == Some(pin.id);
                    ui.horizontal(|ui| {
                        draw_status_dot(ui, dot_col);
                        let resp = ui.selectable_label(selected, format!("{:<7} [{badge}]", pin.name));
                        if sim_high {
                            ui.colored_label(Color32::from_rgb(110, 250, 165), "HIGH");
                        }
                        if resp.clicked() {
                            self.ws.selected_board_pin = Some(pin.id);
                            self.ws.selected_component = None;
                            if let Some(a) = board.pin_anchor(pin) {
                                self.ws.camera.focus_on(a.position(), 0.052);
                            }
                        }
                    });
                }
            });
    }

    fn ui_viewport_3d(&mut self, ui: &mut Ui) {
        let cols = self.project.scene.perfboard_cols;
        let rows = self.project.scene.perfboard_rows;
        let half_x = self.project.scene.perfboard_half_x();
        let half_z = self.project.scene.perfboard_half_z();

        // Compact Viewport Tool Strip
        ui.horizontal(|ui| {
            if ui.small_button("Iso").clicked() {
                self.ws.camera.reset_isometric();
            }
            if ui.small_button("Top").clicked() {
                self.ws.camera.set_top_view();
            }
            if ui.small_button("Front").clicked() {
                self.ws.camera.set_front_view();
            }
            ui.separator();
            ui.checkbox(&mut self.ws.show_pin_labels, "Labels");
            ui.checkbox(&mut self.ws.show_hitboxes, "Hitboxes");
            ui.separator();
            ui.small("Wire:");
            for (name, rgb) in [
                ("Red", [0.95, 0.24, 0.24]),
                ("Blue", [0.28, 0.62, 0.98]),
                ("Green", [0.26, 0.85, 0.44]),
                ("Yellow", [0.96, 0.80, 0.22]),
                ("Black", [0.22, 0.22, 0.26]),
            ] {
                let c32 = Color32::from_rgb(
                    (rgb[0] * 255.0) as u8,
                    (rgb[1] * 255.0) as u8,
                    (rgb[2] * 255.0) as u8,
                );
                let active = self.ws.wire_color_preset == rgb;
                let btn = egui::Button::new(if active { "x" } else { " " })
                    .min_size(Vec2::splat(16.0))
                    .fill(c32);
                if ui.add(btn).on_hover_text(name).clicked() {
                    self.ws.wire_color_preset = rgb;
                }
            }
            if self.ws.pending_wire_start.is_some() {
                ui.separator();
                ui.colored_label(
                    Color32::from_rgb(255, 215, 75),
                    "Wire active: click target pin or hole (Esc to cancel)",
                );
            }
        });

        let avail = ui.available_size().max(Vec2::new(64.0, 64.0));
        let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let aspect = (rect.width() / rect.height()).max(0.1);

        // Camera controls: RMB Orbit, MMB Pan, Scroll Zoom
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                self.ws.camera.zoom(scroll);
            }
        }
        let shift_held = ui.input(|i| i.modifiers.shift);
        if response.dragged_by(PointerButton::Middle) {
            let d = response.drag_delta();
            self.ws.camera.pan(d.x, d.y);
        } else if response.dragged_by(PointerButton::Secondary) {
            let d = response.drag_delta();
            if shift_held {
                self.ws.camera.pan(d.x, d.y);
            } else {
                self.ws.camera.orbit(d.x, d.y);
            }
        }

        let mut cursor_plane_hit: Option<Vec3> = None;
        self.ws.hovered_target = None;

        if let Some(hover_pos) = response.hover_pos()
            && rect.contains(hover_pos)
        {
            let uv = [
                (hover_pos.x - rect.min.x) / rect.width(),
                (hover_pos.y - rect.min.y) / rect.height(),
            ];
            let (ray_orig, ray_dir) = self.ws.camera.screen_to_ray(uv, aspect);
            cursor_plane_hit = ray_plane_y(ray_orig, ray_dir, 0.0);
            self.ws.hovered_target = pick_scene(ray_orig, ray_dir, self.project, self.registry);

            // Grab-Move (`G`) with 3D hitbox collision
            if let Some(grab_id) = self.ws.grab_mode_component
                && let Some(hit) = cursor_plane_hit
                && let Some((cid, rot_deg)) = self
                    .project
                    .scene
                    .components
                    .iter()
                    .find(|c| c.instance_id == grab_id)
                    .map(|c| (c.comp_id.clone(), c.rotation_deg))
            {
                let cand = snap_perfboard_hole(hit, cols, rows);
                if can_place_component(&cid, cand, rot_deg, Some(grab_id), self.project, self.registry)
                    && let Some(inst) = self.project.scene.components.iter_mut().find(|c| c.instance_id == grab_id)
                {
                    inst.position = cand;
                }
            }

            // Drag & Drop new component onto perfboard with hitbox collision
            if let Some(comp_id) = self.ws.dragging_comp_asset.clone()
                && ui.input(|i| i.pointer.any_released())
                && let Some(hit) = cursor_plane_hit
            {
                if let Some(def) = self.registry.component(&comp_id) {
                    let snapped = snap_perfboard_hole(hit, cols, rows);
                    if can_place_component(&def.id, snapped, 0.0, None, self.project, self.registry) {
                        self.undo_stack.push(self.project.scene.clone());
                        let new_id = self.project.scene.add_component(&def.id, &def.name, snapped);
                        self.ws.selected_component = Some(new_id);
                        self.ws.status_message = format!("Placed {} on perfboard.", def.name);
                    } else {
                        self.ws.status_message = "Blocked by hitbox collision.".to_string();
                    }
                }
                self.ws.dragging_comp_asset = None;
            }
        }

        // LMB Drag moves component directly with 3D hitbox check
        if response.drag_started_by(PointerButton::Primary)
            && let Some(PickTarget::ComponentBody { instance_id, .. }) = &self.ws.hovered_target
        {
            self.undo_stack.push(self.project.scene.clone());
            self.ws.selected_component = Some(*instance_id);
        }
        if response.dragged_by(PointerButton::Primary)
            && self.ws.pending_wire_start.is_none()
            && let Some(sel_id) = self.ws.selected_component
            && let Some(hit) = cursor_plane_hit
            && matches!(self.ws.hovered_target, Some(PickTarget::ComponentBody { .. }) | None)
            && let Some((cid, rot_deg)) = self
                .project
                .scene
                .components
                .iter()
                .find(|c| c.instance_id == sel_id)
                .map(|c| (c.comp_id.clone(), c.rotation_deg))
        {
            let cand = snap_perfboard_hole(hit, cols, rows);
            if can_place_component(&cid, cand, rot_deg, Some(sel_id), self.project, self.registry)
                && let Some(inst) = self.project.scene.components.iter_mut().find(|c| c.instance_id == sel_id)
            {
                inst.position = cand;
            }
        }

        // Primary Click: Pin wiring, Component selection/button toggle, Wire selection, OR direct 1-click interactive perfboard hole wiring!
        if response.clicked_by(PointerButton::Primary) {
            if self.ws.grab_mode_component.is_some() {
                self.ws.grab_mode_component = None;
                self.ws.status_message = "Position committed.".to_string();
            } else if let Some(target) = self.ws.hovered_target.clone() {
                if let Some(ep) = target.as_wire_endpoint() {
                    if let Some(start_ep) = self.ws.pending_wire_start.take() {
                        if start_ep != ep {
                            self.undo_stack.push(self.project.scene.clone());
                            if let Some(wid) = self.project.scene.add_wire(start_ep, ep, self.ws.wire_color_preset) {
                                self.ws.selected_wire = Some(wid);
                                self.sim.solve_circuit(self.project, self.registry);
                                self.ws.status_message = "Wire connected.".to_string();
                            }
                        }
                    } else {
                        if let PickTarget::BoardPin { pin_id, .. } = target {
                            self.ws.selected_board_pin = Some(pin_id);
                        }
                        self.ws.pending_wire_start = Some(ep);
                        self.ws.status_message = "Start pin selected - click target pin or perfboard hole.".to_string();
                    }
                } else if let PickTarget::ComponentBody { instance_id, .. } = target {
                    self.ws.selected_component = Some(instance_id);
                    self.ws.selected_board_pin = None;
                    self.ws.selected_wire = None;
                    if let Some(inst) = self.project.scene.components.iter_mut().find(|c| c.instance_id == instance_id)
                        && self.registry.component(&inst.comp_id).is_some_and(|d| d.sim.kind == SimType::Button)
                    {
                        inst.pressed = !inst.pressed;
                        self.sim.solve_circuit(self.project, self.registry);
                    }
                } else if let PickTarget::Wire { wire_id, .. } = target {
                    self.ws.selected_wire = Some(wire_id);
                    self.ws.selected_component = None;
                    self.ws.selected_board_pin = None;
                    self.ws.status_message = format!("Wire #{wire_id} selected (Del to delete).");
                }
            } else if let Some(hit) = cursor_plane_hit
                && hit.x.abs() <= half_x
                && hit.z.abs() <= half_z
            {
                // Every perfboard hole is directly clickable for wiring if unobstructed!
                let (hx, hz) = snap_perfboard_hole_coords(hit, cols, rows);
                let hole_ep = WireEndpoint::PerfboardHole { hx, hz };
                if !can_place_wire_endpoint(&hole_ep, self.project, self.registry) {
                    self.ws.status_message = format!("Perfboard hole ({hx:+}, {hz:+}) blocked by hitbox collision.");
                } else if let Some(start_ep) = self.ws.pending_wire_start.take() {
                    if start_ep != hole_ep {
                        self.undo_stack.push(self.project.scene.clone());
                        if let Some(wid) = self.project.scene.add_wire(start_ep, hole_ep, self.ws.wire_color_preset) {
                            self.ws.selected_wire = Some(wid);
                            self.sim.solve_circuit(self.project, self.registry);
                            self.ws.status_message = format!("Wire plugged into perfboard hole ({hx:+}, {hz:+}).");
                        }
                    }
                } else {
                    self.ws.pending_wire_start = Some(hole_ep);
                    self.ws.selected_component = None;
                    self.ws.selected_board_pin = None;
                    self.ws.status_message = format!("Perfboard hole ({hx:+}, {hz:+}) selected - click target pin or hole.");
                }
            } else {
                self.ws.clear_selection();
            }
        }

        let ppp = ui.ctx().pixels_per_point();
        let target_px = [
            (rect.width() * ppp).round() as u32,
            (rect.height() * ppp).round() as u32,
        ];

        if let (Some(rs), Some(vp)) = (self.render_state, self.viewport_renderer.as_deref_mut()) {
            let params = SceneRenderParams {
                project: self.project,
                registry: self.registry,
                sim: self.sim,
                pin_analysis: self.pin_analysis,
                hovered: self.ws.hovered_target.as_ref(),
                selected_component: self.ws.selected_component,
                selected_board_pin: self.ws.selected_board_pin,
                selected_wire: self.ws.selected_wire,
                pending_wire_start: self.ws.pending_wire_start.as_ref(),
                cursor_world_on_plane: cursor_plane_hit,
                pulse_phase: self.ws.pulse_phase,
                show_hitboxes: self.ws.show_hitboxes,
            };
            vp.render_frame(rs, target_px, &self.ws.camera, &params);
            ui.painter().image(
                vp.texture_id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        let painter = ui.painter_at(rect);
        if self.ws.show_pin_labels
            && let Some(board) = self.registry.board(&self.project.scene.board_id)
        {
            for pin in &board.pins {
                if let Some(anchor) = board.pin_anchor(pin)
                    && let Some((uv, dist)) = self.ws.camera.project_to_uv(anchor.position() + Vec3::Y * 0.0014, aspect)
                    && dist < 0.16
                {
                    let sp = Pos2::new(rect.min.x + uv.x * rect.width(), rect.min.y + uv.y * rect.height());
                    painter.text(
                        sp,
                        Align2::CENTER_BOTTOM,
                        &pin.name,
                        FontId::monospace(9.5),
                        Color32::from_rgba_unmultiplied(230, 236, 245, 210),
                    );
                }
            }
        }

        for inst in &self.project.scene.components {
            if let Some(st) = self.sim.component_states.get(&inst.instance_id)
                && let Some(badge) = &st.active_label
                && let Some((uv, _)) = self.ws.camera.project_to_uv(Vec3::from_array(inst.position) + Vec3::Y * 0.015, aspect)
            {
                let sp = Pos2::new(rect.min.x + uv.x * rect.width(), rect.min.y + uv.y * rect.height());
                painter.text(sp, Align2::CENTER_BOTTOM, badge, FontId::monospace(11.0), Color32::from_rgb(130, 250, 175));
            }
        }

        let hole_hint = cursor_plane_hit
            .filter(|h| h.x.abs() <= half_x && h.z.abs() <= half_z)
            .map(|h| {
                let (hx, hz) = snap_perfboard_hole_coords(h, cols, rows);
                format!("Hole [{hx:+}, {hz:+}] ({cols}x{rows})  |  ")
            })
            .unwrap_or_default();
        painter.text(
            rect.left_bottom() + Vec2::new(10.0, -8.0),
            Align2::LEFT_BOTTOM,
            format!("{hole_hint}RMB: Orbit | MMB: Pan | Scroll: Zoom | LMB Pin/Hole: Wire | G/R/Del"),
            FontId::monospace(11.0),
            Color32::from_rgba_unmultiplied(195, 202, 215, 205),
        );

        if self.ws.dragging_comp_asset.is_some() {
            painter.rect_stroke(rect.shrink(2.0), 4.0, Stroke::new(2.0, theme::ACCENT_HOVER), egui::StrokeKind::Inside);
        }

        if let Some(target) = &self.ws.hovered_target {
            match target {
                PickTarget::BoardPin { pin_id, .. } => {
                    if let Some(board) = self.registry.board(&self.project.scene.board_id)
                        && let Some(pin) = board.find_pin(*pin_id)
                    {
                        let lvl = self.sim.pin_states.get(pin_id).map(|s| s.level * board.power.logic_v).unwrap_or(0.0);
                        response.on_hover_ui_at_pointer(|ui| {
                            ui.strong(format!("{} (ID {})", pin.name, pin.id));
                            ui.label(format!("Functions: {}", pin.functions.join(", ")));
                            ui.label(format!("Voltage: {lvl:.2} V"));
                        });
                    }
                }
                PickTarget::ComponentPin { instance_id, pin_id, .. } => {
                    if let Some(inst) = self.project.scene.components.iter().find(|c| c.instance_id == *instance_id)
                        && let Some(def) = self.registry.component(&inst.comp_id)
                        && let Some(cp) = def.find_pin(pin_id)
                    {
                        response.on_hover_ui_at_pointer(|ui| {
                            ui.strong(format!("{} : {}", inst.label, cp.name));
                            ui.small("Click to connect wire");
                        });
                    }
                }
                PickTarget::ComponentBody { instance_id, .. } => {
                    if let Some(inst) = self.project.scene.components.iter().find(|c| c.instance_id == *instance_id) {
                        response.on_hover_ui_at_pointer(|ui| {
                            ui.strong(&inst.label);
                            ui.small("Drag to move | R = 90 deg | Del = delete");
                        });
                    }
                }
                PickTarget::Wire { wire_id, .. } => {
                    response.on_hover_ui_at_pointer(|ui| {
                        ui.strong(format!("Jumper Wire #{wire_id}"));
                        ui.small("Click to select | Del = delete");
                    });
                }
            }
        }
    }

    fn ui_inspector(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("inspector_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 1. Selected Component Inspector
                if let Some(cid) = self.ws.selected_component {
                    let mut delete_req = false;
                    let mut cand_pos: Option<[f32; 3]> = None;
                    let mut cand_rot: Option<f32> = None;
                    let mut comp_id_owned = String::new();
                    let mut cur_pos = [0.0_f32; 3];
                    let mut cur_rot = 0.0_f32;

                    if let Some(inst) = self.project.scene.components.iter_mut().find(|c| c.instance_id == cid) {
                        ui.heading(&inst.label);
                        ui.label(RichText::new(format!("Type: {}", inst.comp_id)).weak());
                        ui.separator();

                        ui.horizontal(|ui| {
                            ui.label("Label:");
                            ui.text_edit_singleline(&mut inst.label);
                        });

                        let mut hx = (inst.position[0] / PERFBOARD_PITCH).round() as i32;
                        let mut hz = (inst.position[2] / PERFBOARD_PITCH).round() as i32;
                        comp_id_owned = inst.comp_id.clone();
                        cur_pos = inst.position;
                        cur_rot = inst.rotation_deg;
                        ui.horizontal(|ui| {
                            ui.label("Hole X:");
                            if ui.add(egui::DragValue::new(&mut hx).speed(1)).changed() {
                                cand_pos = Some([hx as f32 * PERFBOARD_PITCH, 0.0, cur_pos[2]]);
                            }
                            ui.label("Z:");
                            if ui.add(egui::DragValue::new(&mut hz).speed(1)).changed() {
                                cand_pos = Some([cur_pos[0], 0.0, hz as f32 * PERFBOARD_PITCH]);
                            }
                        });
                        let mut rot_edit = cur_rot;
                        ui.horizontal(|ui| {
                            ui.label("Rotation:");
                            if ui.add(egui::DragValue::new(&mut rot_edit).speed(15.0).range(0.0..=360.0).suffix(" deg")).changed() {
                                cand_rot = Some(rot_edit);
                            }
                        });

                        if let Some(def) = self.registry.component(&inst.comp_id) {
                            ui.separator();
                            ui.strong("Simulation");
                            ui.label(format!("Model: {:?}", def.sim.kind));
                            if def.sim.kind == SimType::Button {
                                ui.add_space(4.0);
                                let lbl = if inst.pressed { "State: PRESSED (Release)" } else { "State: RELEASED (Press)" };
                                if ui.button(lbl).clicked() {
                                    inst.pressed = !inst.pressed;
                                }
                            }
                        }

                        ui.add_space(8.0);
                        if ui.button(RichText::new("Delete Component").color(theme::PIN_CONFLICT_RED)).clicked() {
                            delete_req = true;
                        }
                    }
                    if let Some(new_pos) = cand_pos {
                        if can_place_component(&comp_id_owned, new_pos, cur_rot, Some(cid), self.project, self.registry)
                            && let Some(inst_mut) = self.project.scene.components.iter_mut().find(|c| c.instance_id == cid)
                        {
                            inst_mut.position = new_pos;
                        } else {
                            self.ws.status_message = "Move blocked by hitbox collision.".to_string();
                        }
                    } else if let Some(new_rot) = cand_rot {
                        if can_place_component(&comp_id_owned, cur_pos, new_rot, Some(cid), self.project, self.registry)
                            && let Some(inst_mut) = self.project.scene.components.iter_mut().find(|c| c.instance_id == cid)
                        {
                            inst_mut.rotation_deg = new_rot;
                        } else {
                            self.ws.status_message = "Rotation blocked by hitbox collision.".to_string();
                        }
                    }
                    if delete_req {
                        self.undo_stack.push(self.project.scene.clone());
                        self.project.scene.remove_component(cid);
                        self.ws.selected_component = None;
                    }
                    return;
                }

                // 2. Selected Board Pin Inspector
                if let Some(pid) = self.ws.selected_board_pin
                    && let Some(board) = self.registry.board(&self.project.scene.board_id)
                    && let Some(pin) = board.find_pin(pid)
                {
                    ui.heading(&pin.name);
                    ui.label(format!("Pin ID: {}", pin.id));
                    ui.label(format!("Kind: {:?}", pin.kind));
                    ui.label(format!("Functions: {}", pin.functions.join(", ")));
                    if let Some(ps) = self.sim.pin_states.get(&pid) {
                        ui.separator();
                        ui.strong("Live Telemetry");
                        ui.label(format!("Mode: {:?}", ps.mode));
                        ui.label(format!("Voltage: {:.2} V ({:.0}%)", ps.level * board.power.logic_v, ps.level * 100.0));
                    }
                    return;
                }

                // 3. Default Workbench & Custom Perfboard Size Inspector
                ui.heading("Perfboard Setup");
                ui.horizontal(|ui| {
                    ui.label("Cols:");
                    ui.add(egui::Slider::new(&mut self.project.scene.perfboard_cols, 20..=100));
                });
                ui.horizontal(|ui| {
                    ui.label("Rows:");
                    ui.add(egui::Slider::new(&mut self.project.scene.perfboard_rows, 16..=80));
                });
                let w_mm = self.project.scene.perfboard_cols as f32 * 2.54;
                let h_mm = self.project.scene.perfboard_rows as f32 * 2.54;
                ui.label(RichText::new(format!("Size: {w_mm:.1} x {h_mm:.1} mm (2.54mm pitch)")).small().weak());
                ui.horizontal(|ui| {
                    if ui.small_button("30x20").clicked() {
                        self.project.scene.perfboard_cols = 30;
                        self.project.scene.perfboard_rows = 20;
                    }
                    if ui.small_button("50x36").clicked() {
                        self.project.scene.perfboard_cols = 50;
                        self.project.scene.perfboard_rows = 36;
                    }
                    if ui.small_button("70x50").clicked() {
                        self.project.scene.perfboard_cols = 70;
                        self.project.scene.perfboard_rows = 50;
                    }
                });

                ui.separator();
                ui.heading("Project");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.project.manifest.name);
                });
                if let Some(b) = self.registry.board(&self.project.scene.board_id) {
                    ui.label(format!("Board: {}", b.name));
                    ui.label(format!("Logic: {:.1} V | Max {} mA", b.power.logic_v, b.power.max_ma));
                }
                ui.label(format!("Components: {} | Wires: {}", self.project.scene.components.len(), self.project.scene.wires.len()));

                if !self.project.scene.wires.is_empty() {
                    ui.separator();
                    ui.strong("Wires");
                    let mut remove_wid = None;
                    for w in &self.project.scene.wires {
                        ui.horizontal(|ui| {
                            let sel = self.ws.selected_wire == Some(w.id);
                            if ui.selectable_label(sel, format!("Wire #{}", w.id)).clicked() {
                                self.ws.selected_wire = Some(w.id);
                            }
                            if ui.small_button("x").clicked() {
                                remove_wid = Some(w.id);
                            }
                        });
                    }
                    if let Some(wid) = remove_wid {
                        self.undo_stack.push(self.project.scene.clone());
                        self.project.scene.remove_wire(wid);
                        if self.ws.selected_wire == Some(wid) {
                            self.ws.selected_wire = None;
                        }
                    }
                }
            });
    }

    fn ui_serial_monitor(&mut self, ui: &mut Ui) {
        let mut clear = false;
        self.ws.editor.show_serial_monitor(ui, &self.sim.serial_log, &mut clear);
        if clear {
            self.sim.serial_log.clear();
        }
    }

    fn ui_code_editor(&mut self, ui: &mut Ui) {
        let board = self.registry.board(&self.project.scene.board_id);
        let act = self.ws.editor.show_editor(ui, &mut self.project.code, board, self.sim.running);
        if act.toggle_run {
            if !self.sim.running {
                self.sim.reset(self.project, self.registry);
                self.sim.start(self.project, self.registry);
                self.ws.status_message = "Simulation started.".to_string();
            } else {
                self.sim.running = false;
                self.ws.status_message = "Simulation paused.".to_string();
            }
        }
        if act.step_once {
            self.sim.step_once(self.project, self.registry);
        }
        if act.reset_sim {
            self.sim.reset(self.project, self.registry);
            self.ws.status_message = "Simulation reset.".to_string();
        }
    }
}

fn find_free_perfboard_slot(
    comp_id: &str,
    project: &Project,
    registry: &AssetRegistry,
) -> Option<[f32; 3]> {
    let max_x = ((project.scene.perfboard_cols / 2) as i32) - 4;
    let max_z = ((project.scene.perfboard_rows / 2) as i32) - 4;
    for ring_x in [12_i32, 16, -12, -16, 20, -20] {
        if ring_x.abs() > max_x {
            continue;
        }
        for z in (-max_z..=max_z).step_by(4) {
            let cand = [ring_x as f32 * PERFBOARD_PITCH, 0.0, z as f32 * PERFBOARD_PITCH];
            if can_place_component(comp_id, cand, 0.0, None, project, registry) {
                return Some(cand);
            }
        }
    }
    None
}

fn draw_status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

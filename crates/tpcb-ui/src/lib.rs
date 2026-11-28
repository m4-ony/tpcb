pub mod theme;

use std::collections::BTreeMap;
use egui::{Align2, Color32, FontId, Id, Key, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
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
    OrbitCamera, PERFBOARD_HALF_X, PERFBOARD_HALF_Z, PickTarget, SceneRenderParams,
    ViewportRenderer, can_place_component, pick_scene, ray_plane_y, snap_perfboard_hole,
    snap_perfboard_hole_coords,
};
use tpcb_sim::SimEngine;

pub use theme::apply_blender_theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockTab {
    Assets,
    PinList,
    Viewport3D,
    Properties,
    SerialMonitor,
    CodeEditor,
}

impl DockTab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Assets => "Assets",
            Self::PinList => "Pins",
            Self::Viewport3D => "3D Viewport",
            Self::Properties => "Properties",
            Self::SerialMonitor => "Serial Monitor",
            Self::CodeEditor => "Code Editor",
        }
    }
}

pub fn create_default_dock_state() -> DockState<DockTab> {
    let mut dock = DockState::new(vec![DockTab::Viewport3D]);
    let surface = dock.main_surface_mut();

    // Split bottom for Code-Editor (28% height)
    let [top_area, _editor] =
        surface.split_below(NodeIndex::root(), 0.70, vec![DockTab::CodeEditor]);

    // Split left for Assets + Pin-Liste (20% width)
    let [center_right, left_col] =
        surface.split_left(top_area, 0.20, vec![DockTab::Assets]);
    let [_assets, _pins] =
        surface.split_below(left_col, 0.54, vec![DockTab::PinList]);

    // Split right for Properties + Serial Monitor (24% of remaining)
    let [_viewport, right_col] =
        surface.split_right(center_right, 0.75, vec![DockTab::Properties]);
    let [_props, _serial] =
        surface.split_below(right_col, 0.58, vec![DockTab::SerialMonitor]);

    dock
}

pub struct WorkspaceUi {
    pub dock_state: DockState<DockTab>,
    pub camera: OrbitCamera,
    pub editor: CodeEditorState,
    pub show_pin_labels: bool,
    pub search_assets: String,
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
            search_assets: String::new(),
            selected_component: None,
            selected_board_pin: None,
            selected_wire: None,
            pending_wire_start: None,
            grab_mode_component: None,
            hovered_target: None,
            dragging_comp_asset: None,
            wire_color_preset: [0.30, 0.68, 0.98],
            pulse_phase: 0.0,
            status_message: "Bereit – Klicke Pin A → Pin B zum Verkabeln oder drücke Space für Play.".to_string(),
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

        // Undo / Redo works globally unless typing inside code editor
        let undo_pressed = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND, Key::Z)
        });
        let redo_pressed = ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::Z)
                || i.consume_key(egui::Modifiers::COMMAND, Key::Y)
        });

        if !text_focused && undo_pressed
            && let Some(prev) = undo_stack.undo(&project.scene)
        {
            project.scene = prev;
            sim.solve_circuit(project, registry);
            self.status_message = "Undo ausgeführt.".to_string();
        }
        if !text_focused && redo_pressed
            && let Some(next) = undo_stack.redo(&project.scene)
        {
            project.scene = next;
            sim.solve_circuit(project, registry);
            self.status_message = "Redo ausgeführt.".to_string();
        }

        if text_focused {
            return;
        }

        ctx.input(|i| {
            if i.key_pressed(Key::Space) {
                sim.toggle_play(project, registry);
                self.status_message = if sim.running {
                    "Simulation läuft.".to_string()
                } else {
                    "Simulation pausiert.".to_string()
                };
            }
            if i.key_pressed(Key::Escape) {
                self.clear_selection();
                self.status_message = "Auswahl aufgehoben.".to_string();
            }
            if i.key_pressed(Key::F) {
                if let Some(cid) = self.selected_component
                    && let Some(inst) = project.scene.components.iter().find(|c| c.instance_id == cid)
                {
                    self.camera.focus_on(Vec3::from_array(inst.position), 0.055);
                } else {
                    self.camera.focus_on(Vec3::new(0.0, 0.003, 0.0), 0.088);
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
                    self.status_message =
                        "Bewegen aktiv (Maus bewegen, Linksklick zum Absetzen, Esc zum Abbrechen)."
                            .to_string();
                }
            }
            if i.key_pressed(Key::R)
                && let Some(cid) = self.selected_component
            {
                undo_stack.push(project.scene.clone());
                if let Some(inst) = project
                    .scene
                    .components
                    .iter_mut()
                    .find(|c| c.instance_id == cid)
                {
                    inst.rotation_deg = (inst.rotation_deg + 45.0) % 360.0;
                    self.status_message =
                        format!("{} auf {:.0}° rotiert.", inst.label, inst.rotation_deg);
                }
            }
            if (i.key_pressed(Key::Delete) || i.key_pressed(Key::X))
                && (self.selected_component.is_some() || self.selected_wire.is_some())
            {
                undo_stack.push(project.scene.clone());
                if let Some(cid) = self.selected_component.take() {
                    project.scene.remove_component(cid);
                    self.status_message = "Komponente gelöscht.".to_string();
                } else if let Some(wid) = self.selected_wire.take() {
                    project.scene.remove_wire(wid);
                    self.status_message = "Kabel gelöscht.".to_string();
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

        let mut dock_state = std::mem::replace(
            &mut self.dock_state,
            DockState::new(Vec::new()),
        );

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

        // Clear drag payload once primary button is released outside drop target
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
            DockTab::Assets => self.ui_assets(ui),
            DockTab::PinList => self.ui_pin_list(ui),
            DockTab::Viewport3D => self.ui_viewport_3d(ui),
            DockTab::Properties => self.ui_properties(ui),
            DockTab::SerialMonitor => self.ui_serial_monitor(ui),
            DockTab::CodeEditor => self.ui_code_editor(ui),
        }
    }
}

impl TpcbTabViewer<'_> {
    fn ui_assets(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Search:");
            ui.add(
                egui::TextEdit::singleline(&mut self.ws.search_assets)
                    .hint_text("Filter boards or components..."),
            );
        });
        ui.separator();

        let filter = self.ws.search_assets.to_lowercase();

        ScrollArea::vertical()
            .id_salt("assets_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::CollapsingHeader::new(RichText::new("Boards").strong())
                    .default_open(true)
                    .show(ui, |ui| {
                        for board in self.registry.boards.values() {
                            if !filter.is_empty() && !board.name.to_lowercase().contains(&filter) {
                                continue;
                            }
                            let active = self.project.scene.board_id == board.id;
                            let resp = ui.selectable_label(
                                active,
                                format!("{} ({})", board.name, board.vendor),
                            );
                            if resp.clicked() && !active {
                                self.undo_stack.push(self.project.scene.clone());
                                self.project.scene.board_id = board.id.clone();
                                self.project.scene.wires.clear();
                                self.sim.reset(self.project, self.registry);
                                self.ws.clear_selection();
                                self.ws.status_message = format!("Active board: {}", board.name);
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.label(
                    RichText::new("Components (drag into viewport or click +)")
                        .small()
                        .weak(),
                );

                // Group components by category
                let mut grouped: BTreeMap<ComponentCategory, Vec<_>> = BTreeMap::new();
                for comp in self.registry.components.values() {
                    if !filter.is_empty() && !comp.name.to_lowercase().contains(&filter) {
                        continue;
                    }
                    grouped.entry(comp.category).or_default().push(comp);
                }

                for (cat, list) in grouped {
                    egui::CollapsingHeader::new(RichText::new(cat.display_name()).strong())
                        .default_open(true)
                        .show(ui, |ui| {
                            for comp in list {
                                ui.horizontal(|ui| {
                                    let swatch = Color32::from_rgb(
                                        (comp.sim.color[0] * 255.0) as u8,
                                        (comp.sim.color[1] * 255.0) as u8,
                                        (comp.sim.color[2] * 255.0) as u8,
                                    );
                                    let (rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                    ui.painter().circle_filled(rect.center(), 4.5, swatch);

                                    let drag_resp = ui.add(
                                        egui::Button::new(&comp.name)
                                            .sense(Sense::click_and_drag()),
                                    );
                                    if drag_resp.drag_started() {
                                        self.ws.dragging_comp_asset = Some(comp.id.clone());
                                    }
                                    if drag_resp.double_clicked()
                                        || ui
                                            .small_button("+")
                                            .on_hover_text("Add to scene")
                                            .clicked()
                                    {
                                        self.undo_stack.push(self.project.scene.clone());
                                        let offset =
                                            (self.project.scene.components.len() as f32) * 0.008;
                                        let pos = [0.032, 0.0, -0.016 + (offset % 0.045)];
                                        let id = self.project.scene.add_component(
                                            &comp.id,
                                            &comp.name,
                                            pos,
                                        );
                                        self.ws.selected_component = Some(id);
                                        self.ws.status_message = format!(
                                            "Placed {} (G = Move, R = Rotate).",
                                            comp.name
                                        );
                                    }
                                });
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
            ui.label("No board loaded.");
            return;
        };

        ui.horizontal(|ui| {
            draw_status_dot(ui, theme::PIN_FREE_GREEN);
            ui.label("Free");
            draw_status_dot(ui, theme::PIN_USED_BLUE);
            ui.label("Used");
            draw_status_dot(ui, theme::PIN_CONFLICT_RED);
            ui.label("Conflict");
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

                    let sim_high = self
                        .sim
                        .pin_states
                        .get(&pin.id)
                        .is_some_and(|s| s.level > 0.5);

                    let selected = self.ws.selected_board_pin == Some(pin.id);
                    ui.horizontal(|ui| {
                        draw_status_dot(ui, dot_col);
                        let resp = ui.selectable_label(
                            selected,
                            format!("{:<7} [{badge}]", pin.name),
                        );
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
                        resp.on_hover_text(format!(
                            "ID: {}\nFunctions: {}",
                            pin.id,
                            pin.functions.join(", ")
                        ));
                    });
                }
            });
    }

    fn ui_viewport_3d(&mut self, ui: &mut Ui) {
        // Mini Viewport Overlay Bar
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
            ui.checkbox(&mut self.ws.show_pin_labels, "Pin-Labels");
            ui.separator();
            ui.label(RichText::new("Kabel-Farbe:").small());
            for (name, rgb) in [
                ("Rot", [0.95, 0.24, 0.24]),
                ("Blau", [0.28, 0.62, 0.98]),
                ("Grün", [0.26, 0.85, 0.44]),
                ("Gelb", [0.96, 0.80, 0.22]),
                ("Schwarz", [0.22, 0.22, 0.26]),
            ] {
                let c32 = Color32::from_rgb(
                    (rgb[0] * 255.0) as u8,
                    (rgb[1] * 255.0) as u8,
                    (rgb[2] * 255.0) as u8,
                );
                let active = self.ws.wire_color_preset == rgb;
                let btn = egui::Button::new(if active { "●" } else { "○" }).fill(c32);
                if ui.add(btn).on_hover_text(name).clicked() {
                    self.ws.wire_color_preset = rgb;
                }
            }
            if self.ws.pending_wire_start.is_some() {
                ui.separator();
                ui.colored_label(
                    Color32::from_rgb(255, 215, 75),
                    "Wire Mode: select target pin (Esc to cancel)",
                );
            }
        });

        let avail = ui.available_size().max(Vec2::new(64.0, 64.0));
        let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let aspect = (rect.width() / rect.height()).max(0.1);

        // Camera Orbit / Pan / Zoom controls
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                self.ws.camera.zoom(scroll);
            }
        }

        let shift_held = ui.input(|i| i.modifiers.shift);
        if response.dragged_by(PointerButton::Middle) {
            let delta = response.drag_delta();
            self.ws.camera.pan(delta.x, delta.y);
        } else if response.dragged_by(PointerButton::Secondary) {
            let delta = response.drag_delta();
            if shift_held {
                self.ws.camera.pan(delta.x, delta.y);
            } else {
                self.ws.camera.orbit(delta.x, delta.y);
            }
        }

        // Compute 3D cursor ray & picking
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

            // Handle active Grab-Move (`G`) with 3D Hitbox collision check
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
                let cand = snap_perfboard_hole(hit);
                if can_place_component(&cid, cand, rot_deg, Some(grab_id), self.project)
                    && let Some(inst) = self
                        .project
                        .scene
                        .components
                        .iter_mut()
                        .find(|c| c.instance_id == grab_id)
                {
                    inst.position = cand;
                }
            }

            // Drag & Drop new component from Asset-Panel into 3D perfboard (with hitbox collision check)
            if let Some(comp_id) = self.ws.dragging_comp_asset.clone()
                && ui.input(|i| i.pointer.any_released())
                && let Some(hit) = cursor_plane_hit
            {
                if let Some(def) = self.registry.component(&comp_id) {
                    let snapped = snap_perfboard_hole(hit);
                    if can_place_component(&def.id, snapped, 0.0, None, self.project) {
                        self.undo_stack.push(self.project.scene.clone());
                        let new_id = self.project.scene.add_component(&def.id, &def.name, snapped);
                        self.ws.selected_component = Some(new_id);
                        self.ws.status_message = format!("Placed {} on perfboard.", def.name);
                    } else {
                        self.ws.status_message =
                            "Collision: position overlaps board or another component.".to_string();
                    }
                }
                self.ws.dragging_comp_asset = None;
            }
        }

        // LMB Drag directly moves a component body (with 3D hitbox collision check)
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
            let cand = snap_perfboard_hole(hit);
            if can_place_component(&cid, cand, rot_deg, Some(sel_id), self.project)
                && let Some(inst) = self
                    .project
                    .scene
                    .components
                    .iter_mut()
                    .find(|c| c.instance_id == sel_id)
            {
                inst.position = cand;
            }
        }

        // Handle Primary Click (Pin wiring, Component selection, Interactive Button press!)
        if response.clicked_by(PointerButton::Primary) {
            if self.ws.grab_mode_component.is_some() {
                self.ws.grab_mode_component = None;
                self.ws.status_message = "Position übernommen.".to_string();
            } else if let Some(target) = self.ws.hovered_target.clone() {
                if let Some(ep) = target.as_wire_endpoint() {
                    if let Some(start_ep) = self.ws.pending_wire_start.take() {
                        if start_ep != ep {
                            self.undo_stack.push(self.project.scene.clone());
                            if let Some(wid) = self.project.scene.add_wire(
                                start_ep,
                                ep,
                                self.ws.wire_color_preset,
                            ) {
                                self.ws.selected_wire = Some(wid);
                                self.sim.solve_circuit(self.project, self.registry);
                                self.ws.status_message = "3D-Kabel verbunden!".to_string();
                            }
                        }
                    } else {
                        if let PickTarget::BoardPin { pin_id, .. } = target {
                            self.ws.selected_board_pin = Some(pin_id);
                        }
                        self.ws.pending_wire_start = Some(ep);
                        self.ws.status_message =
                            "Start-Pin gewählt – klicke jetzt auf den Ziel-Pin.".to_string();
                    }
                } else if let PickTarget::ComponentBody { instance_id, .. } = target {
                    self.ws.selected_component = Some(instance_id);
                    self.ws.selected_board_pin = None;
                    self.ws.selected_wire = None;
                    // Toggle tactile button on direct click during simulation!
                    if let Some(inst) = self
                        .project
                        .scene
                        .components
                        .iter_mut()
                        .find(|c| c.instance_id == instance_id)
                        && self
                            .registry
                            .component(&inst.comp_id)
                            .is_some_and(|d| d.sim.kind == SimType::Button)
                    {
                        inst.pressed = !inst.pressed;
                        self.sim.solve_circuit(self.project, self.registry);
                    }
                }
            } else if let Some(hit) = cursor_plane_hit
                && hit.x.abs() <= PERFBOARD_HALF_X
                && hit.z.abs() <= PERFBOARD_HALF_Z
                && (self.ws.pending_wire_start.is_some() || shift_held)
            {
                let (hx, hz) = snap_perfboard_hole_coords(hit);
                let hole_ep = WireEndpoint::PerfboardHole { hx, hz };
                if let Some(start_ep) = self.ws.pending_wire_start.take() {
                    if start_ep != hole_ep {
                        self.undo_stack.push(self.project.scene.clone());
                        if let Some(wid) = self.project.scene.add_wire(
                            start_ep,
                            hole_ep,
                            self.ws.wire_color_preset,
                        ) {
                            self.ws.selected_wire = Some(wid);
                            self.sim.solve_circuit(self.project, self.registry);
                            self.ws.status_message =
                                format!("Wire plugged into perfboard hole ({hx:+}, {hz:+}).");
                        }
                    }
                } else {
                    self.ws.pending_wire_start = Some(hole_ep);
                    self.ws.status_message =
                        format!("Wire start at perfboard hole ({hx:+}, {hz:+}) - click target pin or hole.");
                }
            } else {
                self.ws.pending_wire_start = None;
                self.ws.selected_component = None;
                self.ws.selected_board_pin = None;
                self.ws.selected_wire = None;
            }
        }

        // Render 3D wgpu scene into offscreen texture & paint inside dock tab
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
            };
            vp.render_frame(rs, target_px, &self.ws.camera, &params);

            ui.painter().image(
                vp.texture_id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_rgb(29, 29, 29));
        }

        // 3D Projected Pin Labels & Component State Badges (crisp billboard text)
        let painter = ui.painter_at(rect);
        if self.ws.show_pin_labels
            && let Some(board) = self.registry.board(&self.project.scene.board_id)
        {
            for pin in &board.pins {
                if let Some(anchor) = board.pin_anchor(pin)
                    && let Some((uv, dist)) =
                        self.ws.camera.project_to_uv(anchor.position() + Vec3::Y * 0.0014, aspect)
                    && dist < 0.16
                {
                    let screen_p = Pos2::new(
                        rect.min.x + uv.x * rect.width(),
                        rect.min.y + uv.y * rect.height(),
                    );
                    painter.text(
                        screen_p,
                        Align2::CENTER_BOTTOM,
                        &pin.name,
                        FontId::monospace(9.5),
                        Color32::from_rgba_unmultiplied(230, 236, 245, 210),
                    );
                }
            }
        }

        // Component active simulation badges (e.g. "ON (100%)", "135°", "PRESSED")
        for inst in &self.project.scene.components {
            if let Some(st) = self.sim.component_states.get(&inst.instance_id)
                && let Some(badge) = &st.active_label
                && let Some((uv, _)) = self
                    .ws
                    .camera
                    .project_to_uv(Vec3::from_array(inst.position) + Vec3::Y * 0.015, aspect)
            {
                let sp = Pos2::new(
                    rect.min.x + uv.x * rect.width(),
                    rect.min.y + uv.y * rect.height(),
                );
                painter.text(
                    sp,
                    Align2::CENTER_BOTTOM,
                    badge,
                    FontId::proportional(11.5),
                    Color32::from_rgb(130, 250, 175),
                );
            }
        }

        // Subtle HUD legend + active 2.54mm perfboard hole readout
        let hole_hint = cursor_plane_hit
            .filter(|h| h.x.abs() <= PERFBOARD_HALF_X && h.z.abs() <= PERFBOARD_HALF_Z)
            .map(|h| {
                let (hx, hz) = snap_perfboard_hole_coords(h);
                format!("Perfboard 2.54mm [X:{hx:+} Z:{hz:+}]  |  ")
            })
            .unwrap_or_default();
        painter.text(
            rect.left_bottom() + Vec2::new(10.0, -8.0),
            Align2::LEFT_BOTTOM,
            format!("{hole_hint}RMB: Orbit | MMB: Pan | Scroll: Zoom | Pin->Pin: Wire | G/R/Del | Space: Play"),
            FontId::monospace(11.0),
            Color32::from_rgba_unmultiplied(195, 202, 215, 200),
        );

        // Drag & Drop visual border highlight
        if self.ws.dragging_comp_asset.is_some() {
            painter.rect_stroke(
                rect.shrink(2.0),
                4.0,
                Stroke::new(2.0, theme::ACCENT_HOVER),
                egui::StrokeKind::Inside,
            );
        }

        // Rich Hover Tooltip on 3D Pins / Components
        if let Some(target) = &self.ws.hovered_target {
            match target {
                PickTarget::BoardPin { pin_id, .. } => {
                    if let Some(board) = self.registry.board(&self.project.scene.board_id)
                        && let Some(pin) = board.find_pin(*pin_id)
                    {
                        let lvl = self
                            .sim
                            .pin_states
                            .get(pin_id)
                            .map(|s| s.level * board.power.logic_v)
                            .unwrap_or(0.0);
                        response.on_hover_ui_at_pointer(|ui| {
                            ui.strong(format!("{} (Pin {})", pin.name, pin.id));
                            ui.label(format!("Functions: {}", pin.functions.join(", ")));
                            ui.label(format!("Voltage: {lvl:.2} V"));
                            ui.small("Click to start/end wire");
                        });
                    }
                }
                PickTarget::ComponentPin {
                    instance_id,
                    pin_id,
                    ..
                } => {
                    if let Some(inst) = self
                        .project
                        .scene
                        .components
                        .iter()
                        .find(|c| c.instance_id == *instance_id)
                        && let Some(def) = self.registry.component(&inst.comp_id)
                        && let Some(cp) = def.find_pin(pin_id)
                    {
                        response.on_hover_ui_at_pointer(|ui| {
                            ui.strong(format!("{} : {}", inst.label, cp.name));
                            ui.small("Click to wire");
                        });
                    }
                }
                PickTarget::ComponentBody { instance_id, .. } => {
                    if let Some(inst) = self
                        .project
                        .scene
                        .components
                        .iter()
                        .find(|c| c.instance_id == *instance_id)
                    {
                        response.on_hover_ui_at_pointer(|ui| {
                            ui.strong(&inst.label);
                            ui.small("Ziehen zum Verschieben | R = 45° Drehen | Del = Löschen");
                        });
                    }
                }
            }
        }
    }

    fn ui_properties(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("properties_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 1. Selected Component Inspector
                if let Some(cid) = self.ws.selected_component {
                    let mut delete_req = false;
                    if let Some(inst) = self
                        .project
                        .scene
                        .components
                        .iter_mut()
                        .find(|c| c.instance_id == cid)
                    {
                        ui.heading(&inst.label);
                        ui.label(RichText::new(format!("Type: {}", inst.comp_id)).weak());
                        ui.separator();

                        ui.horizontal(|ui| {
                            ui.label("Bezeichnung:");
                            ui.text_edit_singleline(&mut inst.label);
                        });

                        let mut x_mm = inst.position[0] * 1000.0;
                        let mut z_mm = inst.position[2] * 1000.0;
                        ui.horizontal(|ui| {
                            ui.label("Pos X (mm):");
                            if ui
                                .add(egui::DragValue::new(&mut x_mm).speed(0.5).range(-95.0..=95.0))
                                .changed()
                            {
                                inst.position[0] = x_mm / 1000.0;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Pos Z (mm):");
                            if ui
                                .add(egui::DragValue::new(&mut z_mm).speed(0.5).range(-95.0..=95.0))
                                .changed()
                            {
                                inst.position[2] = z_mm / 1000.0;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Rotation (°):");
                            ui.add(
                                egui::DragValue::new(&mut inst.rotation_deg)
                                    .speed(5.0)
                                    .range(0.0..=360.0),
                            );
                        });

                        if let Some(def) = self.registry.component(&inst.comp_id) {
                            ui.separator();
                            ui.strong("Simulations-Parameter");
                            ui.label(format!("Modell: {:?}", def.sim.kind));
                            if def.sim.forward_voltage > 0.0 {
                                ui.label(format!(
                                    "Flussspannung: {:.1} V @ {:.0} mA",
                                    def.sim.forward_voltage, def.sim.forward_current_ma
                                ));
                            }
                            if def.sim.kind == SimType::Button {
                                ui.add_space(4.0);
                                let btn_txt = if inst.pressed {
                                    "State: PRESSED (Release)"
                                } else {
                                    "State: RELEASED (Press)"
                                };
                                if ui.button(btn_txt).clicked() {
                                    inst.pressed = !inst.pressed;
                                }
                            }
                        }

                        ui.add_space(8.0);
                        if ui
                            .button(RichText::new("Delete Component").color(theme::PIN_CONFLICT_RED))
                            .clicked()
                        {
                            delete_req = true;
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
                    if let Some(bus) = &pin.bus {
                        ui.label(format!("Bus: {bus}"));
                    }
                    if let Some(ps) = self.sim.pin_states.get(&pid) {
                        ui.separator();
                        ui.strong("Live State");
                        ui.label(format!("Mode: {:?}", ps.mode));
                        ui.label(format!(
                            "Voltage: {:.2} V ({:.0}%)",
                            ps.level * board.power.logic_v,
                            ps.level * 100.0
                        ));
                    }
                    return;
                }

                // 3. Default Project & Wiring Overview
                ui.heading("Project Overview");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.project.manifest.name);
                });
                if let Some(b) = self.registry.board(&self.project.scene.board_id) {
                    ui.label(format!("Board: {} ({})", b.name, b.vendor));
                    ui.label(format!(
                        "Logic: {:.1} V | Max: {} mA",
                        b.power.logic_v, b.power.max_ma
                    ));
                }
                ui.label(format!(
                    "Components: {}",
                    self.project.scene.components.len()
                ));
                ui.label(format!("Wires: {}", self.project.scene.wires.len()));

                if !self.project.scene.wires.is_empty() {
                    ui.separator();
                    ui.strong("Netlist / Wires");
                    let mut remove_wid = None;
                    for w in &self.project.scene.wires {
                        ui.horizontal(|ui| {
                            let sel = self.ws.selected_wire == Some(w.id);
                            if ui
                                .selectable_label(sel, format!("Wire #{}", w.id))
                                .clicked()
                            {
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
        self.ws
            .editor
            .show_serial_monitor(ui, &self.sim.serial_log, &mut clear);
        if clear {
            self.sim.serial_log.clear();
        }
    }

    fn ui_code_editor(&mut self, ui: &mut Ui) {
        let board = self.registry.board(&self.project.scene.board_id);
        let act = self
            .ws
            .editor
            .show_editor(ui, &mut self.project.code, board, self.sim.running);

        if act.toggle_run {
            if !self.sim.running {
                self.sim.reset(self.project, self.registry);
                self.sim.start(self.project, self.registry);
                self.ws.status_message = "Code kompiliert & Simulation gestartet!".to_string();
            } else {
                self.sim.running = false;
                self.ws.status_message = "Simulation pausiert.".to_string();
            }
        }
        if act.step_once {
            self.sim.step_once(self.project, self.registry);
        }
        if act.reset_sim {
            self.sim.reset(self.project, self.registry);
            self.ws.status_message = "Simulation reset to t = 0.00s.".to_string();
        }
    }
}

fn draw_status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

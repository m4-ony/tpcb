pub mod theme;

use egui::{
    Align2, Color32, FontId, Grid, Id, Key, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use egui_wgpu::RenderState;
use glam::Vec3;
use serde::{Deserialize, Serialize};

use tpcb_core::{
    AssetRegistry, ComponentCategory, PinAnalysis, Project, SceneState, SimType, UndoStack,
    WireEndpoint, analyze_pins,
};
use tpcb_editor::CodeEditorState;
use tpcb_render::{
    OrbitCamera, PERFBOARD_BOTTOM_Y, PERFBOARD_PITCH, PERFBOARD_TOP_Y, PickTarget,
    SceneRenderParams, ViewportRenderer, ViewportSlot, can_place_component,
    can_place_wire_endpoint, is_through_hole_component_pin, pick_scene, ray_plane_y,
    snap_perfboard_hole, snap_perfboard_hole_coords,
};
use tpcb_sim::SimEngine;

pub use theme::apply_blender_theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockTab {
    Library,
    Outliner,
    Viewport3D,
    Inspector,
    CodeEditor,
    Diagnostics,
}

impl DockTab {
    pub const ALL: [Self; 6] = [
        Self::Viewport3D,
        Self::Outliner,
        Self::Inspector,
        Self::Library,
        Self::CodeEditor,
        Self::Diagnostics,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Library => "LIBRARY",
            Self::Outliner => "OUTLINER",
            Self::Viewport3D => "3D VIEWPORT",
            Self::Inspector => "INSPECTOR",
            Self::CodeEditor => "FIRMWARE",
            Self::Diagnostics => "SERIAL / ERC",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolMode {
    Select,
    Use,
    Wire,
    Solder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibraryMode {
    Components,
    Boards,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiagTab {
    Serial,
    Erc,
}

/// Dense Power-User EDA/CAD Dock Layout:
/// - Left (18.5%): `[OUTLINER]`
/// - Center: `[3D VIEWPORT]`
/// - Right (21%): `[INSPECTOR]` top (50%) + `[LIBRARY]` bottom (50%)
/// - Bottom (25%): `[FIRMWARE]` (64%) | `[SERIAL / ERC]` (36%)
pub fn create_default_dock_state() -> DockState<DockTab> {
    let mut dock = DockState::new(vec![DockTab::Viewport3D]);
    let surface = dock.main_surface_mut();

    let [main_row, bottom_row] =
        surface.split_below(NodeIndex::root(), 0.75, vec![DockTab::CodeEditor]);
    let [_editor, _diag] =
        surface.split_right(bottom_row, 0.64, vec![DockTab::Diagnostics]);

    let [center_right, _left_col] =
        surface.split_left(main_row, 0.185, vec![DockTab::Outliner]);

    let [_viewport, right_col] =
        surface.split_right(center_right, 0.79, vec![DockTab::Inspector]);
    let [_inspector, _library] =
        surface.split_below(right_col, 0.50, vec![DockTab::Library]);

    dock
}

pub struct WorkspaceUi {
    pub dock_state: DockState<DockTab>,
    pub camera: OrbitCamera,
    pub bottom_camera: OrbitCamera,
    pub bottom_viewport_open: bool,
    pub editor: CodeEditorState,
    pub tool_mode: ToolMode,
    pub code_popout: bool,
    pub show_pin_labels: bool,
    pub show_hitboxes: bool,
    pub search_assets: String,
    library_mode: LibraryMode,
    diag_tab: DiagTab,
    category_filter: Option<ComponentCategory>,
    pub selected_component: Option<u64>,
    pub selected_board_pin: Option<u32>,
    pub selected_wire: Option<u64>,
    pub selected_trace: Option<u64>,
    pub pending_wire_start: Option<WireEndpoint>,
    pub pending_trace_start: Option<(i32, i32, bool)>,
    pub grab_mode_component: Option<u64>,
    pub turning_pot_id: Option<u64>,
    pub hovered_target: Option<PickTarget>,
    pub hovered_target_bottom: Option<PickTarget>,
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
            bottom_camera: OrbitCamera::bottom_default(),
            bottom_viewport_open: false,
            editor: CodeEditorState::default(),
            tool_mode: ToolMode::Select,
            code_popout: false,
            show_pin_labels: true,
            show_hitboxes: false,
            search_assets: String::new(),
            library_mode: LibraryMode::Components,
            diag_tab: DiagTab::Serial,
            category_filter: None,
            selected_component: None,
            selected_board_pin: None,
            selected_wire: None,
            selected_trace: None,
            pending_wire_start: None,
            pending_trace_start: None,
            grab_mode_component: None,
            turning_pot_id: None,
            hovered_target: None,
            hovered_target_bottom: None,
            dragging_comp_asset: None,
            wire_color_preset: [0.30, 0.68, 0.98],
            pulse_phase: 0.0,
            status_message: "READY".to_string(),
        }
    }
}

impl WorkspaceUi {
    pub fn reset_layout(&mut self) {
        self.dock_state = create_default_dock_state();
    }

    pub fn has_tab(&self, tab: DockTab) -> bool {
        self.dock_state.find_tab(&tab).is_some()
    }

    pub fn remove_tab(&mut self, tab: DockTab) {
        if let Some(path) = self.dock_state.find_tab(&tab) {
            self.dock_state.remove_tab(path);
        }
    }

    pub fn insert_tab(&mut self, tab: DockTab) {
        if let Some(path) = self.dock_state.find_tab(&tab) {
            let _ = self.dock_state.set_active_tab(path);
            self.dock_state.set_focused_node_and_surface(path.node_path());
            return;
        }
        if self.dock_state.main_surface().num_tabs() == 0 {
            self.dock_state = DockState::new(vec![tab]);
            return;
        }

        let find_main = |dock: &DockState<DockTab>, needle: DockTab| {
            dock.main_surface()
                .find_tab(&needle)
                .map(|(node, _)| node)
        };

        match tab {
            DockTab::Library => {
                if let Some(node) = find_main(&self.dock_state, DockTab::Inspector) {
                    self.dock_state
                        .main_surface_mut()
                        .split_below(node, 0.50, vec![tab]);
                } else if let Some(node) = find_main(&self.dock_state, DockTab::Viewport3D) {
                    self.dock_state
                        .main_surface_mut()
                        .split_right(node, 0.79, vec![tab]);
                } else {
                    self.dock_state.push_to_first_leaf(tab);
                }
            }
            DockTab::Inspector => {
                if let Some(node) = find_main(&self.dock_state, DockTab::Library) {
                    self.dock_state
                        .main_surface_mut()
                        .split_above(node, 0.50, vec![tab]);
                } else if let Some(node) = find_main(&self.dock_state, DockTab::Viewport3D) {
                    self.dock_state
                        .main_surface_mut()
                        .split_right(node, 0.79, vec![tab]);
                } else {
                    self.dock_state.push_to_first_leaf(tab);
                }
            }
            DockTab::Outliner => {
                if let Some(node) = find_main(&self.dock_state, DockTab::Viewport3D) {
                    self.dock_state
                        .main_surface_mut()
                        .split_left(node, 0.22, vec![tab]);
                } else {
                    self.dock_state.push_to_first_leaf(tab);
                }
            }
            DockTab::Viewport3D => {
                if let Some(node) = find_main(&self.dock_state, DockTab::Outliner) {
                    self.dock_state
                        .main_surface_mut()
                        .split_right(node, 0.22, vec![tab]);
                } else if let Some(node) = find_main(&self.dock_state, DockTab::Inspector)
                    .or_else(|| find_main(&self.dock_state, DockTab::Library))
                {
                    self.dock_state
                        .main_surface_mut()
                        .split_left(node, 0.78, vec![tab]);
                } else {
                    self.dock_state.push_to_first_leaf(tab);
                }
            }
            DockTab::CodeEditor => {
                if let Some(node) = find_main(&self.dock_state, DockTab::Diagnostics) {
                    self.dock_state
                        .main_surface_mut()
                        .split_left(node, 0.64, vec![tab]);
                } else if self
                    .dock_state
                    .main_surface()
                    .root_node()
                    .is_some_and(|n| !n.is_empty())
                {
                    self.dock_state
                        .main_surface_mut()
                        .split_below(NodeIndex::root(), 0.75, vec![tab]);
                } else {
                    self.dock_state.push_to_first_leaf(tab);
                }
            }
            DockTab::Diagnostics => {
                if let Some(node) = find_main(&self.dock_state, DockTab::CodeEditor) {
                    self.dock_state
                        .main_surface_mut()
                        .split_right(node, 0.64, vec![tab]);
                } else if self
                    .dock_state
                    .main_surface()
                    .root_node()
                    .is_some_and(|n| !n.is_empty())
                {
                    self.dock_state
                        .main_surface_mut()
                        .split_below(NodeIndex::root(), 0.75, vec![tab]);
                } else {
                    self.dock_state.push_to_first_leaf(tab);
                }
            }
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected_component = None;
        self.selected_board_pin = None;
        self.selected_wire = None;
        self.selected_trace = None;
        self.pending_wire_start = None;
        self.pending_trace_start = None;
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
            self.status_message = "UNDO".to_string();
        }
        if !text_focused
            && redo_pressed
            && let Some(next) = undo_stack.redo(&project.scene)
        {
            project.scene = next;
            sim.solve_circuit(project, registry);
            self.status_message = "REDO".to_string();
        }

        if text_focused {
            return;
        }

        ctx.input(|i| {
            if i.key_pressed(Key::Space) {
                sim.toggle_play(project, registry);
                self.status_message = if sim.running { "SIM RUNNING" } else { "SIM PAUSED" }.to_string();
            }
            if i.key_pressed(Key::Period) {
                sim.step_once(project, registry);
                self.status_message = "SIM STEP +50ms".to_string();
            }
            if i.key_pressed(Key::V) {
                self.tool_mode = ToolMode::Select;
                self.pending_wire_start = None;
                self.pending_trace_start = None;
                self.status_message = "TOOL: SELECT [V] (Place / Move / Rotate)".to_string();
            }
            if i.key_pressed(Key::U) {
                self.tool_mode = ToolMode::Use;
                self.pending_wire_start = None;
                self.pending_trace_start = None;
                self.grab_mode_component = None;
                self.dragging_comp_asset = None;
                self.status_message = "TOOL: USE [U] (Interact with buttons & switches)".to_string();
            }
            if i.key_pressed(Key::W) {
                self.tool_mode = ToolMode::Wire;
                self.pending_trace_start = None;
                self.grab_mode_component = None;
                self.status_message = "TOOL: WIRE [W]".to_string();
            }
            if i.key_pressed(Key::T) {
                self.tool_mode = ToolMode::Solder;
                self.pending_wire_start = None;
                self.grab_mode_component = None;
                self.status_message = "TOOL: SOLDER BRIDGE [T]".to_string();
            }
            if i.key_pressed(Key::H) {
                self.show_hitboxes = !self.show_hitboxes;
            }
            if i.key_pressed(Key::L) {
                self.show_pin_labels = !self.show_pin_labels;
            }
            if i.key_pressed(Key::Num7) {
                self.camera.set_top_view();
            }
            if i.key_pressed(Key::Num9) {
                self.camera.set_bottom_view();
            }
            if i.key_pressed(Key::Num1) {
                self.camera.set_front_view();
            }
            if i.key_pressed(Key::Num3) {
                self.camera.yaw = std::f32::consts::FRAC_PI_2;
                self.camera.pitch = 0.22;
            }
            if i.key_pressed(Key::Num0) {
                self.camera.reset_isometric();
            }
            if i.key_pressed(Key::Escape) {
                self.clear_selection();
                self.status_message = "DESELECT".to_string();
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
                && self.tool_mode == ToolMode::Select
                && let Some(cid) = self.selected_component
            {
                if self.grab_mode_component == Some(cid) {
                    self.grab_mode_component = None;
                } else {
                    undo_stack.push(project.scene.clone());
                    self.grab_mode_component = Some(cid);
                    self.status_message = "GRAB [G]: LMB COMMIT | ESC CANCEL".to_string();
                }
            }
            if i.key_pressed(Key::R)
                && self.tool_mode == ToolMode::Select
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
                        self.status_message = format!("ROTATE {label} -> {next_rot:.0} DEG");
                    }
                } else {
                    self.status_message = "ROTATION BLOCKED BY HITBOX".to_string();
                }
            }
            if (i.key_pressed(Key::Delete) || i.key_pressed(Key::X))
                && self.tool_mode != ToolMode::Use
                && (self.selected_component.is_some()
                    || self.selected_wire.is_some()
                    || self.selected_trace.is_some())
            {
                undo_stack.push(project.scene.clone());
                if let Some(cid) = self.selected_component.take() {
                    project.scene.remove_component(cid);
                    sim.solve_circuit(project, registry);
                    self.status_message = "DELETED COMPONENT".to_string();
                } else if let Some(wid) = self.selected_wire.take() {
                    project.scene.remove_wire(wid);
                    sim.solve_circuit(project, registry);
                    self.status_message = "DELETED NET WIRE".to_string();
                } else if let Some(tid) = self.selected_trace.take() {
                    project.scene.remove_trace(tid);
                    sim.solve_circuit(project, registry);
                    self.status_message = "DELETED SOLDER BRIDGE".to_string();
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        render_state: Option<&RenderState>,
        mut viewport_renderer: Option<&mut ViewportRenderer>,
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
                viewport_renderer: viewport_renderer.as_deref_mut(),
                project,
                registry,
                sim,
                undo_stack,
                pin_analysis: &pin_analysis,
            };

            DockArea::new(&mut dock_state)
                .style(dock_style)
                .show_close_buttons(true)
                .show_inside(ui, &mut viewer);
        }
        self.dock_state = dock_state;

        // Separate OS window showing ONLY the underside of the perfboard
        if self.bottom_viewport_open {
            let mut keep_open = true;
            let ctx = ui.ctx().clone();
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("tpcb_bottom_viewport"),
                egui::ViewportBuilder::default()
                    .with_title("T-PCB // Perfboard Underside (2D)")
                    .with_inner_size([760.0, 560.0])
                    .with_min_inner_size([380.0, 280.0]),
                |ui, _class| {
                    if ui.ctx().input(|i| i.viewport().close_requested()) {
                        keep_open = false;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            show_3d_viewport_panel(
                                ui,
                                self,
                                render_state,
                                viewport_renderer.as_deref_mut(),
                                project,
                                registry,
                                sim,
                                undo_stack,
                                &pin_analysis,
                                ViewportSlot::Bottom,
                            );
                        });
                },
            );
            if !keep_open {
                self.bottom_viewport_open = false;
            }
        }

        // Pop-out OS window for the Firmware Code Editor (separate viewport when popped out)
        if self.code_popout {
            let mut keep_open = true;
            let ctx = ui.ctx().clone();
            let title = format!("T-PCB Firmware Editor - {} ({})", project.code.filename, project.code.language.display_name());
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("tpcb_code_editor_popout"),
                egui::ViewportBuilder::default()
                    .with_title(title)
                    .with_inner_size([760.0, 560.0])
                    .with_min_inner_size([420.0, 300.0]),
                |ui, _class| {
                    if ui.ctx().input(|i| i.viewport().close_requested()) {
                        keep_open = false;
                    }
                    egui::CentralPanel::default().show(ui, |ui| {
                        let board = registry.board(&project.scene.board_id);
                        let act = self.editor.show_editor(ui, &mut project.code, board, sim.running, true);
                        apply_editor_action(act, self, project, registry, sim);
                    });
                },
            );
            if !keep_open {
                self.code_popout = false;
            }
        }

        if ui.input(|i| i.pointer.any_released()) {
            self.dragging_comp_asset = None;
        }
    }
}

fn apply_editor_action(
    act: tpcb_editor::EditorAction,
    ws: &mut WorkspaceUi,
    project: &Project,
    registry: &AssetRegistry,
    sim: &mut SimEngine,
) {
    if act.toggle_popout {
        ws.code_popout = !ws.code_popout;
    }
    if act.language_changed {
        sim.reset(project, registry);
        ws.status_message = format!("CODE CONVERTED TO {}", project.code.language.display_name());
    }
    if act.toggle_run {
        if !sim.running {
            sim.reset(project, registry);
            sim.start(project, registry);
            ws.status_message = "SIM RUNNING".to_string();
        } else {
            sim.running = false;
            ws.status_message = "SIM PAUSED".to_string();
        }
    }
    if act.step_once {
        sim.step_once(project, registry);
    }
    if act.reset_sim {
        sim.reset(project, registry);
        ws.status_message = "SIM RESET".to_string();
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
        RichText::new(tab.title()).monospace().size(10.0).into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match *tab {
            DockTab::Library => self.ui_library(ui),
            DockTab::Outliner => self.ui_outliner(ui),
            DockTab::Viewport3D => self.ui_viewport_3d(ui),
            DockTab::Inspector => self.ui_inspector(ui),
            DockTab::CodeEditor => self.ui_code_editor(ui),
            DockTab::Diagnostics => self.ui_diagnostics(ui),
        }
    }
}

impl TpcbTabViewer<'_> {
    fn ui_library(&mut self, ui: &mut Ui) {
        let board_count = self.registry.boards.len();
        let part_count = self.registry.components.len();
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.ws.library_mode,
                LibraryMode::Components,
                format!("PARTS ({part_count})"),
            );
            ui.selectable_value(
                &mut self.ws.library_mode,
                LibraryMode::Boards,
                format!("MCU ({board_count})"),
            );
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.ws.search_assets)
                .hint_text("Filter ID / name...")
                .desired_width(f32::INFINITY),
        );

        let filter = self.ws.search_assets.to_lowercase();

        if self.ws.library_mode == LibraryMode::Boards {
            ui.separator();
            ScrollArea::vertical()
                .id_salt("lib_boards_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Grid::new("mcu_lib_grid")
                        .num_columns(3)
                        .striped(true)
                        .spacing([6.0, 3.0])
                        .show(ui, |ui| {
                            for board in self.registry.boards.values() {
                                if !filter.is_empty() && !board.name.to_lowercase().contains(&filter) {
                                    continue;
                                }
                                let active = self.project.scene.board_id == board.id;
                                if ui.selectable_label(active, &board.name).clicked() && !active {
                                    self.undo_stack.push(self.project.scene.clone());
                                    self.project.scene.board_id = board.id.clone();
                                    self.project.scene.wires.clear();
                                    self.sim.reset(self.project, self.registry);
                                    self.ws.clear_selection();
                                    self.ws.status_message = format!("MCU: {}", board.id);
                                }
                                ui.monospace(format!("{:.1}V", board.power.logic_v));
                                ui.monospace(format!("{}P", board.pins.len()));
                                ui.end_row();
                            }
                        });
                });
            return;
        }

        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.ws.category_filter.is_none(), "ALL").clicked() {
                self.ws.category_filter = None;
            }
            for (cat, code) in [
                (ComponentCategory::Led, "LED"),
                (ComponentCategory::Switch, "SW"),
                (ComponentCategory::Display, "DSP"),
                (ComponentCategory::Sensor, "SNS"),
                (ComponentCategory::Actuator, "ACT"),
                (ComponentCategory::Passive, "PAS"),
            ] {
                if ui.selectable_label(self.ws.category_filter == Some(cat), code).clicked() {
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
                    if !filter.is_empty()
                        && !comp.name.to_lowercase().contains(&filter)
                        && !comp.id.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let swatch = Color32::from_rgb(
                            (comp.sim.color[0] * 255.0) as u8,
                            (comp.sim.color[1] * 255.0) as u8,
                            (comp.sim.color[2] * 255.0) as u8,
                        );
                        draw_status_rect(ui, swatch);

                        let btn = ui.add(
                            egui::Button::new(format!("{} ({}P)", comp.name, comp.pins.len()))
                                .min_size(Vec2::new(ui.available_width() - 24.0, 18.0))
                                .sense(Sense::click_and_drag()),
                        );
                        if btn.drag_started() && self.ws.tool_mode == ToolMode::Select {
                            self.ws.dragging_comp_asset = Some(comp.id.clone());
                        }
                        if btn.double_clicked() || ui.small_button("+").clicked() {
                            if self.ws.tool_mode != ToolMode::Select {
                                self.ws.tool_mode = ToolMode::Select;
                                self.ws.pending_wire_start = None;
                                self.ws.pending_trace_start = None;
                            }
                            if let Some(free_pos) = find_free_perfboard_slot(&comp.id, self.project, self.registry) {
                                self.undo_stack.push(self.project.scene.clone());
                                let id = self.project.scene.add_component(&comp.id, &comp.name, free_pos);
                                self.ws.selected_component = Some(id);
                                self.ws.status_message = format!("ADD {} (#{id})", comp.id);
                            } else {
                                self.ws.status_message = "NO FREE GRID SLOT".to_string();
                            }
                        }
                    });
                }
            });
    }

    fn ui_outliner(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("outliner_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                theme::section_header(ui, "WORKBENCH ROOT");
                ui.monospace(format!(
                    "PERFBOARD {}x{} (2.54mm)",
                    self.project.scene.perfboard_cols, self.project.scene.perfboard_rows
                ));
                ui.monospace(format!("MCU: {}", self.project.scene.board_id));

                theme::section_header(
                    ui,
                    &format!("INSTANCES ({})", self.project.scene.components.len()),
                );
                let mut del_comp = None;
                for inst in &self.project.scene.components {
                    let hx = (inst.position[0] / PERFBOARD_PITCH).round() as i32;
                    let hz = (inst.position[2] / PERFBOARD_PITCH).round() as i32;
                    let sel = self.ws.selected_component == Some(inst.instance_id);
                    ui.horizontal(|ui| {
                        let resp = ui.selectable_label(
                            sel,
                            RichText::new(format!(
                                "#{:<2} {:<14} [{hx:+},{hz:+}]",
                                inst.instance_id, inst.label
                            ))
                            .monospace(),
                        );
                        if resp.clicked() {
                            self.ws.selected_component = Some(inst.instance_id);
                            self.ws.selected_board_pin = None;
                            self.ws.selected_wire = None;
                        }
                        if resp.double_clicked() {
                            self.ws.camera.focus_on(Vec3::from_array(inst.position), 0.052);
                        }
                        if ui.small_button("x").clicked() {
                            del_comp = Some(inst.instance_id);
                        }
                    });
                }
                if let Some(cid) = del_comp {
                    self.undo_stack.push(self.project.scene.clone());
                    self.project.scene.remove_component(cid);
                    if self.ws.selected_component == Some(cid) {
                        self.ws.selected_component = None;
                    }
                }

                theme::section_header(ui, &format!("NET WIRES ({})", self.project.scene.wires.len()));
                let mut del_wire = None;
                for w in &self.project.scene.wires {
                    let sel = self.ws.selected_wire == Some(w.id);
                    ui.horizontal(|ui| {
                        let c32 = Color32::from_rgb(
                            (w.color[0] * 255.0) as u8,
                            (w.color[1] * 255.0) as u8,
                            (w.color[2] * 255.0) as u8,
                        );
                        draw_status_rect(ui, c32);
                        if ui
                            .selectable_label(
                                sel,
                                RichText::new(format!(
                                    "W#{:<2} {} -> {}",
                                    w.id,
                                    fmt_endpoint(&w.from),
                                    fmt_endpoint(&w.to)
                                ))
                                .monospace(),
                            )
                            .clicked()
                        {
                            self.ws.selected_wire = Some(w.id);
                            self.ws.selected_component = None;
                        }
                        if ui.small_button("x").clicked() {
                            del_wire = Some(w.id);
                        }
                    });
                }
                if let Some(wid) = del_wire {
                    self.undo_stack.push(self.project.scene.clone());
                    self.project.scene.remove_wire(wid);
                    self.sim.solve_circuit(self.project, self.registry);
                    if self.ws.selected_wire == Some(wid) {
                        self.ws.selected_wire = None;
                    }
                }

                theme::section_header(
                    ui,
                    &format!("SOLDER BRIDGES ({})", self.project.scene.traces.len()),
                );
                let mut del_trace = None;
                for tr in &self.project.scene.traces {
                    let sel = self.ws.selected_trace == Some(tr.id);
                    ui.horizontal(|ui| {
                        draw_status_rect(ui, Color32::from_rgb(190, 198, 210));
                        let side = if tr.bottom_side { "BOT" } else { "TOP" };
                        if ui
                            .selectable_label(
                                sel,
                                RichText::new(format!(
                                    "S#{:<2} [{side}] ({:+},{:+})->({:+},{:+})",
                                    tr.id, tr.from_hx, tr.from_hz, tr.to_hx, tr.to_hz
                                ))
                                .monospace(),
                            )
                            .clicked()
                        {
                            self.ws.selected_trace = Some(tr.id);
                            self.ws.selected_wire = None;
                            self.ws.selected_component = None;
                        }
                        if ui.small_button("x").clicked() {
                            del_trace = Some(tr.id);
                        }
                    });
                }
                if let Some(tid) = del_trace {
                    self.undo_stack.push(self.project.scene.clone());
                    self.project.scene.remove_trace(tid);
                    self.sim.solve_circuit(self.project, self.registry);
                    if self.ws.selected_trace == Some(tid) {
                        self.ws.selected_trace = None;
                    }
                }
            });
    }

    fn ui_viewport_3d(&mut self, ui: &mut Ui) {
        show_3d_viewport_panel(
            ui,
            self.ws,
            self.render_state,
            self.viewport_renderer.as_deref_mut(),
            self.project,
            self.registry,
            self.sim,
            self.undo_stack,
            self.pin_analysis,
            ViewportSlot::Main,
        );
    }

    fn ui_inspector(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("inspector_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 1. Component Property Table
                if let Some(cid) = self.ws.selected_component {
                    let mut delete_req = false;
                    if let Some(inst) = self.project.scene.components.iter_mut().find(|c| c.instance_id == cid) {
                        theme::section_header(ui, &format!("INSTANCE #{} PROPERTIES", inst.instance_id));

                        Grid::new("comp_prop_grid")
                            .num_columns(2)
                            .striped(true)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                ui.label("Part ID");
                                ui.monospace(&inst.comp_id);
                                ui.end_row();

                                ui.label("Designator");
                                ui.text_edit_singleline(&mut inst.label);
                                ui.end_row();

                                let mut hx = (inst.position[0] / PERFBOARD_PITCH).round() as i32;
                                let mut hz = (inst.position[2] / PERFBOARD_PITCH).round() as i32;
                                ui.label("Grid Pad (X, Z)");
                                ui.horizontal(|ui| {
                                    if ui.add(egui::DragValue::new(&mut hx).speed(1).prefix("X:")).changed() {
                                        inst.position[0] = hx as f32 * PERFBOARD_PITCH;
                                    }
                                    if ui.add(egui::DragValue::new(&mut hz).speed(1).prefix("Z:")).changed() {
                                        inst.position[2] = hz as f32 * PERFBOARD_PITCH;
                                    }
                                });
                                ui.end_row();

                                ui.label("World (mm)");
                                ui.monospace(format!(
                                    "{:.2}, {:.2}",
                                    inst.position[0] * 1000.0,
                                    inst.position[2] * 1000.0
                                ));
                                ui.end_row();

                                ui.label("Orientation");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut inst.rotation_deg).speed(15.0).range(0.0..=360.0).suffix(" deg"));
                                    if ui.small_button("+90").clicked() {
                                        inst.rotation_deg = (inst.rotation_deg + 90.0) % 360.0;
                                    }
                                });
                                ui.end_row();
                            });

                        if let Some(def) = self.registry.component(&inst.comp_id) {
                            theme::section_header(ui, "ELECTRICAL / SIM");
                            Grid::new("comp_sim_grid")
                                .num_columns(2)
                                .striped(true)
                                .spacing([8.0, 3.0])
                                .show(ui, |ui| {
                                    ui.label("Sim Model");
                                    ui.monospace(format!("{:?}", def.sim.kind));
                                    ui.end_row();

                                    ui.label("Vf / If");
                                    ui.monospace(format!("{:.1}V / {:.0}mA", def.sim.forward_voltage, def.sim.forward_current_ma));
                                    ui.end_row();

                                    if let Some(r_ohm) = def.sim.resistance_ohm {
                                        ui.label("Resistance");
                                        ui.monospace(format!("{r_ohm:.0} Ohm"));
                                        ui.end_row();
                                    }
                                });

                            if def.sim.kind == SimType::Button {
                                ui.add_space(4.0);
                                let lbl = if inst.pressed { "ACTUATOR: CLOSED [CLICK TO OPEN]" } else { "ACTUATOR: OPEN [CLICK TO CLOSE]" };
                                if ui.button(lbl).clicked() {
                                    inst.pressed = !inst.pressed;
                                }
                            } else if inst.comp_id == "potentiometer-10k" {
                                ui.add_space(4.0);
                                let mut pct = inst.value.clamp(0.0, 1.0) * 100.0;
                                let changed = ui
                                    .add(
                                        egui::Slider::new(&mut pct, 0.0..=100.0)
                                            .text("Dial")
                                            .suffix("%")
                                            .fixed_decimals(0),
                                    )
                                    .changed();
                                if changed {
                                    inst.value = (pct / 100.0).clamp(0.0, 1.0);
                                }
                                let logic_v = self
                                    .registry
                                    .board(&self.project.scene.board_id)
                                    .map(|b| b.power.logic_v)
                                    .unwrap_or(3.3);
                                let ohm = inst.value.clamp(0.0, 1.0) * 10.0;
                                ui.horizontal(|ui| {
                                    for (lbl, v) in [("0%", 0.0_f32), ("25%", 0.25), ("50%", 0.5), ("75%", 0.75), ("100%", 1.0)] {
                                        if ui.small_button(lbl).clicked() {
                                            inst.value = v;
                                        }
                                    }
                                });
                                ui.monospace(format!(
                                    "Wiper: {ohm:.2} kOhm | Est: {:.2} V (of {logic_v:.1}V)",
                                    inst.value.clamp(0.0, 1.0) * logic_v
                                ));
                            }
                        }

                        ui.add_space(6.0);
                        if ui.button(RichText::new("DELETE INSTANCE [DEL]").color(theme::PIN_CONFLICT_RED)).clicked() {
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

                // 2. Pin Property Table
                if let Some(pid) = self.ws.selected_board_pin
                    && let Some(board) = self.registry.board(&self.project.scene.board_id)
                    && let Some(pin) = board.find_pin(pid)
                {
                    theme::section_header(ui, &format!("MCU PIN :: {}", pin.name));
                    Grid::new("pin_prop_grid")
                        .num_columns(2)
                        .striped(true)
                        .spacing([8.0, 3.0])
                        .show(ui, |ui| {
                            ui.label("Numeric ID");
                            ui.monospace(pin.id.to_string());
                            ui.end_row();

                            ui.label("Class");
                            ui.monospace(format!("{:?}", pin.kind));
                            ui.end_row();

                            ui.label("Mux / Alt");
                            ui.monospace(pin.functions.join(", "));
                            ui.end_row();

                            if let Some(bus) = &pin.bus {
                                ui.label("Bus");
                                ui.monospace(bus);
                                ui.end_row();
                            }

                            if let Some(ps) = self.sim.pin_states.get(&pid) {
                                ui.label("IO Direction");
                                ui.monospace(format!("{:?}", ps.mode));
                                ui.end_row();

                                ui.label("Live Level");
                                ui.monospace(format!(
                                    "{:.2} V ({:.0}%)",
                                    ps.level * board.power.logic_v,
                                    ps.level * 100.0
                                ));
                                ui.end_row();
                            }
                        });
                    return;
                }

                // 3. Workbench, Perfboard Matrix & MCU Spec Tables
                theme::section_header(ui, "PERFBOARD MATRIX (2.54MM)");
                Grid::new("perfboard_prop_grid")
                    .num_columns(2)
                    .striped(true)
                    .spacing([8.0, 3.0])
                    .show(ui, |ui| {
                        ui.label("Columns (X)");
                        ui.add(egui::Slider::new(&mut self.project.scene.perfboard_cols, 20..=100));
                        ui.end_row();

                        ui.label("Rows (Z)");
                        ui.add(egui::Slider::new(&mut self.project.scene.perfboard_rows, 16..=80));
                        ui.end_row();

                        let w_mm = self.project.scene.perfboard_cols as f32 * 2.54;
                        let h_mm = self.project.scene.perfboard_rows as f32 * 2.54;
                        ui.label("Physical Dim");
                        ui.monospace(format!("{w_mm:.1} x {h_mm:.1} mm"));
                        ui.end_row();

                        ui.label("Total Pads");
                        ui.monospace(format!(
                            "{}",
                            self.project.scene.perfboard_cols * self.project.scene.perfboard_rows
                        ));
                        ui.end_row();
                    });

                ui.horizontal(|ui| {
                    for (lbl, c, r) in [("30x20", 30, 20), ("50x36", 50, 36), ("70x50", 70, 50), ("90x64", 90, 64)] {
                        if ui.small_button(lbl).clicked() {
                            self.project.scene.perfboard_cols = c;
                            self.project.scene.perfboard_rows = r;
                        }
                    }
                });

                theme::section_header(ui, "ACTIVE MCU SPECIFICATION");
                if let Some(b) = self.registry.board(&self.project.scene.board_id) {
                    let has_glb = self.registry.board_glb_overrides.contains_key(&b.id);
                    Grid::new("mcu_spec_grid")
                        .num_columns(2)
                        .striped(true)
                        .spacing([8.0, 3.0])
                        .show(ui, |ui| {
                            ui.label("Project");
                            ui.text_edit_singleline(&mut self.project.manifest.name);
                            ui.end_row();

                            ui.label("Board");
                            ui.monospace(&b.name);
                            ui.end_row();

                            ui.label("Vendor");
                            ui.monospace(&b.vendor);
                            ui.end_row();

                            ui.label("Logic / Imax");
                            ui.monospace(format!("{:.1}V / {}mA", b.power.logic_v, b.power.max_ma));
                            ui.end_row();

                            ui.label("3D Geometry");
                            ui.monospace(if has_glb { "CUSTOM .GLB" } else { "PROCEDURAL + 1K SILK" });
                            ui.end_row();
                        });
                }
            });
    }

    fn ui_diagnostics(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.ws.diag_tab, DiagTab::Serial, "SERIAL MONITOR");
            let err_cnt = self.pin_analysis.conflicts.len();
            let erc_lbl = if err_cnt == 0 {
                "ERC / POWER [OK]".to_string()
            } else {
                format!("ERC / POWER [{err_cnt} ERR]")
            };
            ui.selectable_value(&mut self.ws.diag_tab, DiagTab::Erc, erc_lbl);
        });
        ui.separator();

        match self.ws.diag_tab {
            DiagTab::Serial => {
                let mut clear = false;
                self.ws.editor.show_serial_monitor(ui, &self.sim.serial_log, &mut clear);
                if clear {
                    self.sim.serial_log.clear();
                }
            }
            DiagTab::Erc => {
                ScrollArea::vertical()
                    .id_salt("erc_diag_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Compute live current budget
                        let mut est_ma = 0.0_f32;
                        for inst in &self.project.scene.components {
                            if let Some(def) = self.registry.component(&inst.comp_id)
                                && let Some(st) = self.sim.component_states.get(&inst.instance_id)
                            {
                                est_ma += def.sim.forward_current_ma * st.brightness.clamp(0.0, 1.0);
                            }
                        }
                        let max_ma = self
                            .registry
                            .board(&self.project.scene.board_id)
                            .map(|b| b.power.max_ma)
                            .unwrap_or(500);

                        Grid::new("erc_summary_grid")
                            .num_columns(2)
                            .striped(true)
                            .spacing([10.0, 3.0])
                            .show(ui, |ui| {
                                ui.label("Active Load Est.");
                                ui.monospace(format!("{est_ma:.1} mA / {max_ma} mA"));
                                ui.end_row();

                                ui.label("Netlist Nodes");
                                ui.monospace(format!(
                                    "{} parts, {} wires",
                                    self.project.scene.components.len(),
                                    self.project.scene.wires.len()
                                ));
                                ui.end_row();
                            });

                        ui.separator();
                        if self.pin_analysis.conflicts.is_empty() {
                            ui.colored_label(theme::PIN_FREE_GREEN, "ERC PASS: 0 electrical conflicts detected.");
                        } else {
                            for c in &self.pin_analysis.conflicts {
                                ui.colored_label(theme::PIN_CONFLICT_RED, format!("[ERR] {c}"));
                            }
                        }
                    });
            }
        }
    }

    fn ui_code_editor(&mut self, ui: &mut Ui) {
        if self.ws.code_popout {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(RichText::new("Firmware Editor is open in a popped-out window.").weak());
                    ui.add_space(8.0);
                    if ui.button("Dock Back Here").clicked() {
                        self.ws.code_popout = false;
                    }
                });
            });
            return;
        }
        let board = self.registry.board(&self.project.scene.board_id);
        let act = self
            .ws
            .editor
            .show_editor(ui, &mut self.project.code, board, self.sim.running, false);
        apply_editor_action(act, self.ws, self.project, self.registry, self.sim);
    }
}

#[allow(clippy::too_many_arguments)]
fn show_3d_viewport_panel(
    ui: &mut Ui,
    ws: &mut WorkspaceUi,
    render_state: Option<&RenderState>,
    viewport_renderer: Option<&mut ViewportRenderer>,
    project: &mut Project,
    registry: &AssetRegistry,
    sim: &mut SimEngine,
    undo_stack: &mut UndoStack<SceneState>,
    pin_analysis: &PinAnalysis,
    slot: ViewportSlot,
) {
    let is_bottom_win = slot == ViewportSlot::Bottom;
    let cols = project.scene.perfboard_cols;
    let rows = project.scene.perfboard_rows;
    let half_x = project.scene.perfboard_half_x();
    let half_z = project.scene.perfboard_half_z();

    // Compact Power-User Viewport Header Strip
    ui.horizontal(|ui| {
        if ui
            .selectable_value(&mut ws.tool_mode, ToolMode::Select, "[V] SEL")
            .on_hover_text("Place, move (G/drag) and rotate (R) components only")
            .changed()
        {
            ws.pending_wire_start = None;
            ws.pending_trace_start = None;
        }
        if ui
            .selectable_value(&mut ws.tool_mode, ToolMode::Use, "[U] USE")
            .on_hover_text("Operate buttons & interactive components without moving or wiring")
            .changed()
        {
            ws.pending_wire_start = None;
            ws.pending_trace_start = None;
            ws.grab_mode_component = None;
            ws.dragging_comp_asset = None;
        }
        if ui
            .selectable_value(&mut ws.tool_mode, ToolMode::Wire, "[W] WIRE")
            .on_hover_text("Connect Dupont jumper wires between pins and free holes")
            .changed()
        {
            ws.pending_trace_start = None;
            ws.grab_mode_component = None;
        }
        if ui
            .selectable_value(&mut ws.tool_mode, ToolMode::Solder, "[T] SOLDER")
            .on_hover_text("Draw grey solder bridges manually between perfboard holes")
            .changed()
        {
            ws.pending_wire_start = None;
            ws.grab_mode_component = None;
        }
        ui.separator();
        if is_bottom_win {
            if ui
                .small_button("RESET 2D")
                .on_hover_text("Reset 2D view and pan to center")
                .clicked()
            {
                ws.bottom_camera = OrbitCamera::bottom_default();
            }
            ui.toggle_value(&mut ws.show_hitboxes, "AABB [H]");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("CLOSE").clicked() {
                    ws.bottom_viewport_open = false;
                }
                ui.colored_label(Color32::from_rgb(130, 195, 255), "2D UNDERSIDE");
            });
        } else {
            if ui.small_button("[0] ISO").clicked() {
                ws.camera.reset_isometric();
            }
            if ui.small_button("[7] TOP").clicked() {
                ws.camera.set_top_view();
            }
            if ui
                .small_button("[9] BOT")
                .on_hover_text("View underside of perfboard")
                .clicked()
            {
                ws.camera.set_bottom_view();
            }
            if ui.small_button("[1] FRNT").clicked() {
                ws.camera.set_front_view();
            }
            if ui.small_button("[3] SIDE").clicked() {
                ws.camera.yaw = std::f32::consts::FRAC_PI_2;
                ws.camera.pitch = 0.22;
            }
            ui.separator();
            ui.toggle_value(&mut ws.show_pin_labels, "LBL [L]");
            ui.toggle_value(&mut ws.show_hitboxes, "AABB [H]");
            ui.separator();
            for (name, rgb) in [
                ("RED", [0.95, 0.24, 0.24]),
                ("BLU", [0.28, 0.62, 0.98]),
                ("GRN", [0.26, 0.85, 0.44]),
                ("YLW", [0.96, 0.80, 0.22]),
                ("BLK", [0.22, 0.22, 0.26]),
            ] {
                let c32 = Color32::from_rgb(
                    (rgb[0] * 255.0) as u8,
                    (rgb[1] * 255.0) as u8,
                    (rgb[2] * 255.0) as u8,
                );
                let active = ws.wire_color_preset == rgb;
                let btn = egui::Button::new(if active { "*" } else { " " })
                    .min_size(Vec2::new(15.0, 15.0))
                    .fill(c32);
                if ui.add(btn).on_hover_text(name).clicked() {
                    ws.wire_color_preset = rgb;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if ws.bottom_viewport_open {
                    "BOT WIN [ON]"
                } else {
                    "+ BOT WIN"
                };
                if ui
                    .selectable_label(ws.bottom_viewport_open, lbl)
                    .on_hover_text("Open a separate window showing only the underside of the perfboard")
                    .clicked()
                {
                    ws.bottom_viewport_open = !ws.bottom_viewport_open;
                }
            });
        }
    });

    let avail = ui.available_size().max(Vec2::new(64.0, 64.0));
    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
    let aspect = (rect.width() / rect.height()).max(0.1);

    let cam = if is_bottom_win {
        &mut ws.bottom_camera
    } else {
        &mut ws.camera
    };

    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let mut turned_pot: Option<(String, f32)> = None;
            if ws.tool_mode == ToolMode::Use {
                let prev_hover = if is_bottom_win {
                    &ws.hovered_target_bottom
                } else {
                    &ws.hovered_target
                };
                if let Some(
                    PickTarget::ComponentBody { instance_id, .. }
                    | PickTarget::ComponentPin { instance_id, .. },
                ) = prev_hover
                    && let Some(inst) = project
                        .scene
                        .components
                        .iter_mut()
                        .find(|c| c.instance_id == *instance_id && c.comp_id == "potentiometer-10k")
                {
                    inst.value = (inst.value + scroll * 0.0025).clamp(0.0, 1.0);
                    turned_pot = Some((inst.label.clone(), inst.value));
                }
            }
            if let Some((label, val)) = turned_pot {
                sim.solve_circuit(project, registry);
                ws.status_message = format!("POT {label}: {:.0}% ({:.2} kOhm)", val * 100.0, val * 10.0);
            } else {
                cam.zoom(scroll);
            }
        }
    }
    let shift_held = ui.input(|i| i.modifiers.shift);
    if response.dragged_by(PointerButton::Middle) {
        let d = response.drag_delta();
        cam.pan(d.x, d.y);
    } else if response.dragged_by(PointerButton::Secondary) {
        let d = response.drag_delta();
        if shift_held || is_bottom_win {
            cam.pan(d.x, d.y);
        } else {
            cam.orbit(d.x, d.y);
        }
    }

    let view_from_below = is_bottom_win || cam.is_viewing_from_below();
    let cam_snapshot = cam.clone();

    let mut cursor_plane_hit: Option<Vec3> = None;
    let hovered_slot = if is_bottom_win {
        &mut ws.hovered_target_bottom
    } else {
        &mut ws.hovered_target
    };
    *hovered_slot = None;

    if let Some(hover_pos) = response.hover_pos()
        && rect.contains(hover_pos)
    {
        let uv = [
            (hover_pos.x - rect.min.x) / rect.width(),
            (hover_pos.y - rect.min.y) / rect.height(),
        ];
        let (ray_orig, ray_dir) = cam_snapshot.screen_to_ray(uv, aspect);
        let plane_y = if view_from_below {
            PERFBOARD_BOTTOM_Y
        } else {
            PERFBOARD_TOP_Y
        };
        cursor_plane_hit = ray_plane_y(ray_orig, ray_dir, plane_y);
        *hovered_slot = pick_scene(ray_orig, ray_dir, project, registry);

        // Grab-Move (`G`) only active in Select mode
        if ws.tool_mode == ToolMode::Select
            && let Some(grab_id) = ws.grab_mode_component
            && let Some(hit) = cursor_plane_hit
            && let Some((cid, rot_deg)) = project
                .scene
                .components
                .iter()
                .find(|c| c.instance_id == grab_id)
                .map(|c| (c.comp_id.clone(), c.rotation_deg))
        {
            let cand = snap_perfboard_hole(hit, cols, rows);
            if can_place_component(&cid, cand, rot_deg, Some(grab_id), project, registry)
                && let Some(inst) = project.scene.components.iter_mut().find(|c| c.instance_id == grab_id)
            {
                inst.position = cand;
            }
        }

        // Drag & Drop new component onto perfboard only in Select mode
        if ws.tool_mode == ToolMode::Select
            && let Some(comp_id) = ws.dragging_comp_asset.clone()
            && ui.input(|i| i.pointer.any_released())
            && let Some(hit) = cursor_plane_hit
        {
            if let Some(def) = registry.component(&comp_id) {
                let snapped = snap_perfboard_hole(hit, cols, rows);
                if can_place_component(&def.id, snapped, 0.0, None, project, registry) {
                    undo_stack.push(project.scene.clone());
                    let new_id = project.scene.add_component(&def.id, &def.name, snapped);
                    ws.selected_component = Some(new_id);
                    ws.status_message = format!("PLACED {} (#{new_id})", def.id);
                } else {
                    ws.status_message = "AABB COLLISION BLOCKED".to_string();
                }
            }
            ws.dragging_comp_asset = None;
        }
    }

    let hovered_snapshot = hovered_slot.clone();

    if response.drag_started_by(PointerButton::Primary)
        && ws.tool_mode == ToolMode::Use
        && let Some(
            PickTarget::ComponentBody { instance_id, .. }
            | PickTarget::ComponentPin { instance_id, .. },
        ) = &hovered_snapshot
        && project
            .scene
            .components
            .iter()
            .any(|c| c.instance_id == *instance_id && c.comp_id == "potentiometer-10k")
    {
        undo_stack.push(project.scene.clone());
        ws.turning_pot_id = Some(*instance_id);
        ws.selected_component = Some(*instance_id);
    }
    if response.dragged_by(PointerButton::Primary)
        && ws.tool_mode == ToolMode::Use
        && let Some(pot_id) = ws.turning_pot_id
    {
        let delta = response.drag_delta();
        let dv = delta.x * 0.005 - delta.y * 0.003;
        if dv.abs() > 0.0001
            && let Some(inst) = project
                .scene
                .components
                .iter_mut()
                .find(|c| c.instance_id == pot_id)
        {
            inst.value = (inst.value + dv).clamp(0.0, 1.0);
            let label = inst.label.clone();
            let val = inst.value;
            sim.solve_circuit(project, registry);
            ws.status_message = format!("POT {label}: {:.0}% ({:.2} kOhm)", val * 100.0, val * 10.0);
        }
    } else if ws.turning_pot_id.is_some() && !response.dragged_by(PointerButton::Primary) {
        ws.turning_pot_id = None;
    }

    if response.drag_started_by(PointerButton::Primary)
        && ws.tool_mode == ToolMode::Select
        && let Some(PickTarget::ComponentBody { instance_id, .. }) = &hovered_snapshot
    {
        undo_stack.push(project.scene.clone());
        ws.selected_component = Some(*instance_id);
    }
    if response.dragged_by(PointerButton::Primary)
        && ws.tool_mode == ToolMode::Select
        && let Some(sel_id) = ws.selected_component
        && let Some(hit) = cursor_plane_hit
        && matches!(hovered_snapshot, Some(PickTarget::ComponentBody { .. }) | None)
        && let Some((cid, rot_deg)) = project
            .scene
            .components
            .iter()
            .find(|c| c.instance_id == sel_id)
            .map(|c| (c.comp_id.clone(), c.rotation_deg))
    {
        let cand = snap_perfboard_hole(hit, cols, rows);
        if can_place_component(&cid, cand, rot_deg, Some(sel_id), project, registry)
            && let Some(inst) = project.scene.components.iter_mut().find(|c| c.instance_id == sel_id)
        {
            inst.position = cand;
        }
    }

    if response.clicked_by(PointerButton::Primary) {
        match ws.tool_mode {
            // SELECT MODE: place, select, move, rotate only — never draw wires or solder bridges
            ToolMode::Select => {
                if ws.grab_mode_component.is_some() {
                    ws.grab_mode_component = None;
                    ws.status_message = "COMMIT TRANSFORM".to_string();
                } else if let Some(target) = hovered_snapshot.clone() {
                    match target {
                        PickTarget::ComponentBody { instance_id, .. }
                        | PickTarget::ComponentPin { instance_id, .. } => {
                            ws.selected_component = Some(instance_id);
                            ws.selected_board_pin = None;
                            ws.selected_wire = None;
                            ws.selected_trace = None;
                        }
                        PickTarget::BoardPin { pin_id, .. } => {
                            ws.selected_board_pin = Some(pin_id);
                            ws.selected_component = None;
                            ws.selected_wire = None;
                            ws.selected_trace = None;
                        }
                        PickTarget::Wire { wire_id, .. } => {
                            ws.selected_wire = Some(wire_id);
                            ws.selected_component = None;
                            ws.selected_board_pin = None;
                            ws.selected_trace = None;
                            ws.status_message = format!("SELECTED NET WIRE #{wire_id}");
                        }
                        PickTarget::SolderTrace { trace_id, .. } => {
                            ws.selected_trace = Some(trace_id);
                            ws.selected_wire = None;
                            ws.selected_component = None;
                            ws.selected_board_pin = None;
                            ws.status_message = format!("SELECTED SOLDER BRIDGE #{trace_id}");
                        }
                    }
                } else {
                    ws.clear_selection();
                }
            }

            // USE MODE: interact ONLY with buttons and interactive components (no moving, no wiring, no deleting)
            ToolMode::Use => {
                if let Some(
                    PickTarget::ComponentBody { instance_id, .. }
                    | PickTarget::ComponentPin { instance_id, .. },
                ) = hovered_snapshot.clone()
                {
                    let mut toggled: Option<(String, bool)> = None;
                    let mut pot_hint: Option<(String, f32)> = None;
                    let mut readonly_label: Option<String> = None;
                    if let Some(inst) = project
                        .scene
                        .components
                        .iter_mut()
                        .find(|c| c.instance_id == instance_id)
                        && let Some(def) = registry.component(&inst.comp_id)
                    {
                        if def.sim.kind == SimType::Button {
                            inst.pressed = !inst.pressed;
                            toggled = Some((inst.label.clone(), inst.pressed));
                        } else if inst.comp_id == "potentiometer-10k" {
                            ws.selected_component = Some(instance_id);
                            pot_hint = Some((inst.label.clone(), inst.value));
                        } else {
                            readonly_label = Some(inst.label.clone());
                        }
                    }
                    if let Some((label, pressed)) = toggled {
                        sim.solve_circuit(project, registry);
                        ws.status_message = format!(
                            "{label} -> {}",
                            if pressed { "PRESSED" } else { "RELEASED" }
                        );
                    } else if let Some((label, val)) = pot_hint {
                        ws.status_message = format!(
                            "POT {label}: {:.0}% (drag or scroll to turn)",
                            val * 100.0
                        );
                    } else if let Some(label) = readonly_label {
                        ws.status_message = format!("USE: {label} (read-only)");
                    }
                }
            }

            // SOLDER MODE: manually draw grey solder bridges between perfboard holes
            ToolMode::Solder => {
                if let Some(hit) = cursor_plane_hit
                    && hit.x.abs() <= half_x
                    && hit.z.abs() <= half_z
                {
                    let (hx, hz) = snap_perfboard_hole_coords(hit, cols, rows);
                    let bottom_side = view_from_below;
                    if let Some((shx, shz, s_bottom)) = ws.pending_trace_start.take() {
                        if (shx, shz) != (hx, hz) {
                            undo_stack.push(project.scene.clone());
                            if let Some(tid) = project.scene.add_trace((shx, shz), (hx, hz), s_bottom) {
                                ws.selected_trace = Some(tid);
                                sim.solve_circuit(project, registry);
                                ws.status_message = format!(
                                    "SOLDER BRIDGE #{tid} [{shx:+},{shz:+}] -> [{hx:+},{hz:+}]"
                                );
                            }
                        }
                    } else {
                        ws.pending_trace_start = Some((hx, hz, bottom_side));
                        ws.selected_component = None;
                        ws.selected_board_pin = None;
                        ws.selected_wire = None;
                        ws.status_message =
                            format!("SOLDER START [{hx:+},{hz:+}] -> SELECT TARGET HOLE");
                    }
                } else if let Some(PickTarget::SolderTrace { trace_id, .. }) = hovered_snapshot {
                    ws.selected_trace = Some(trace_id);
                    ws.status_message = format!("SELECTED SOLDER BRIDGE #{trace_id}");
                } else {
                    ws.pending_trace_start = None;
                }
            }

            // WIRE MODE: connect Dupont jumper cables between board/header pins and free perfboard holes
            ToolMode::Wire => {
                if let Some(target) = hovered_snapshot.clone() {
                    if let Some(ep) = target.as_wire_endpoint() {
                        if is_through_hole_component_pin(&ep, project, registry) {
                            ws.status_message =
                                "THT LEAD UNDER COMPONENT: PLUG INTO FREE HOLE & USE SOLDER [T]"
                                    .to_string();
                        } else if let Some(start_ep) = ws.pending_wire_start.take() {
                            if start_ep != ep {
                                if !can_place_wire_endpoint(&ep, project, registry) {
                                    ws.status_message = "TARGET PIN BLOCKED BY HITBOX".to_string();
                                } else {
                                    undo_stack.push(project.scene.clone());
                                    if let Some(wid) =
                                        project.scene.add_wire(start_ep, ep, ws.wire_color_preset)
                                    {
                                        ws.selected_wire = Some(wid);
                                        sim.solve_circuit(project, registry);
                                        ws.status_message = format!("NET WIRE #{wid} CREATED");
                                    }
                                }
                            }
                        } else {
                            if let PickTarget::BoardPin { pin_id, .. } = target {
                                ws.selected_board_pin = Some(pin_id);
                            }
                            ws.pending_wire_start = Some(ep);
                            ws.status_message = "SELECT TARGET PIN OR HOLE".to_string();
                        }
                    } else if let PickTarget::Wire { wire_id, .. } = target {
                        ws.selected_wire = Some(wire_id);
                        ws.status_message = format!("SELECTED NET WIRE #{wire_id}");
                    }
                } else if let Some(hit) = cursor_plane_hit
                    && hit.x.abs() <= half_x
                    && hit.z.abs() <= half_z
                {
                    let (hx, hz) = snap_perfboard_hole_coords(hit, cols, rows);
                    let hole_ep = WireEndpoint::PerfboardHole { hx, hz };
                    if !can_place_wire_endpoint(&hole_ep, project, registry) {
                        ws.status_message = "HOLE OCCUPIED BY HITBOX".to_string();
                    } else if let Some(start_ep) = ws.pending_wire_start.take() {
                        if start_ep != hole_ep {
                            undo_stack.push(project.scene.clone());
                            if let Some(wid) =
                                project.scene.add_wire(start_ep, hole_ep, ws.wire_color_preset)
                            {
                                ws.selected_wire = Some(wid);
                                sim.solve_circuit(project, registry);
                                ws.status_message =
                                    format!("NET WIRE #{wid} -> HOLE [{hx:+},{hz:+}]");
                            }
                        }
                    } else {
                        ws.pending_wire_start = Some(hole_ep);
                        ws.status_message = format!("START HOLE [{hx:+},{hz:+}] -> SELECT TARGET");
                    }
                } else {
                    ws.pending_wire_start = None;
                }
            }
        }
    }

    if is_bottom_win
        && (response.clicked() || response.dragged() || ws.pending_trace_start.is_some())
    {
        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
    }

    let ppp = ui.ctx().pixels_per_point();
    let target_px = [
        (rect.width() * ppp).round() as u32,
        (rect.height() * ppp).round() as u32,
    ];

    if let (Some(rs), Some(vp)) = (render_state, viewport_renderer) {
        let params = SceneRenderParams {
            project,
            registry,
            sim,
            pin_analysis,
            hovered: hovered_snapshot.as_ref(),
            selected_component: ws.selected_component,
            selected_board_pin: ws.selected_board_pin,
            selected_wire: ws.selected_wire,
            selected_trace: ws.selected_trace,
            pending_wire_start: ws.pending_wire_start.as_ref(),
            pending_trace_start: ws.pending_trace_start,
            cursor_world_on_plane: cursor_plane_hit,
            view_from_below,
            pulse_phase: ws.pulse_phase,
            show_hitboxes: ws.show_hitboxes,
        };
        vp.render_frame_slot(slot, rs, target_px, &cam_snapshot, &params);
        ui.painter().image(
            vp.texture_id_for(slot),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    let painter = ui.painter_at(rect);

    // 3D Projected Pin Labels (top view only, compact 8.8pt CAD monospace)
    if !is_bottom_win
        && ws.show_pin_labels
        && let Some(board) = registry.board(&project.scene.board_id)
    {
        for pin in &board.pins {
            if let Some(anchor) = board.pin_anchor(pin)
                && let Some((uv, dist)) =
                    cam_snapshot.project_to_uv(anchor.position() + Vec3::Y * 0.0014, aspect)
                && dist < 0.145
            {
                let sp = Pos2::new(
                    rect.min.x + uv.x * rect.width(),
                    rect.min.y + uv.y * rect.height(),
                );
                painter.text(
                    sp,
                    Align2::CENTER_BOTTOM,
                    &pin.name,
                    FontId::monospace(8.8),
                    Color32::from_rgba_unmultiplied(218, 226, 238, 200),
                );
            }
        }
    }

    if !is_bottom_win {
        for inst in &project.scene.components {
            if let Some(def) = registry.component(&inst.comp_id) {
                for cpin in &def.pins {
                    if let Some(anchor) = def.pin_anchor(cpin) {
                        let wp = inst.world_pin_pos(anchor.position());
                        if let Some((uv, _)) = cam_snapshot.project_to_uv(wp + Vec3::Y * 0.0012, aspect) {
                            let sp = Pos2::new(
                                rect.min.x + uv.x * rect.width(),
                                rect.min.y + uv.y * rect.height(),
                            );
                            painter.text(
                                sp,
                                Align2::CENTER_BOTTOM,
                                &cpin.name,
                                FontId::monospace(8.8),
                                Color32::from_rgb(225, 232, 240),
                            );
                        }
                    }
                }
            }
            let has_badge = sim
                .component_states
                .get(&inst.instance_id)
                .and_then(|s| s.active_label.as_ref())
                .is_some();
            if ws.show_pin_labels
                && !has_badge
                && let Some((uv, dist)) = cam_snapshot
                    .project_to_uv(Vec3::from_array(inst.position) + Vec3::Y * 0.019, aspect)
                && dist < 0.22
            {
                let sp = Pos2::new(
                    rect.min.x + uv.x * rect.width(),
                    rect.min.y + uv.y * rect.height(),
                );
                painter.text(
                    sp,
                    Align2::CENTER_BOTTOM,
                    &inst.label,
                    FontId::monospace(9.2),
                    Color32::from_rgba_unmultiplied(245, 212, 128, 230),
                );
            }
            if let Some(st) = sim.component_states.get(&inst.instance_id)
                && let Some(badge) = &st.active_label
                && let Some((uv, _)) = cam_snapshot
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
                    FontId::monospace(9.8),
                    Color32::from_rgb(120, 245, 168),
                );
            }
        }
    }

    // Active mode indicator in top-left of canvas so it never squeezes the header bar
    if ws.pending_wire_start.is_some() {
        painter.text(
            rect.left_top() + Vec2::new(8.0, 6.0),
            Align2::LEFT_TOP,
            "NET ROUTING ACTIVE [ESC CANCEL]",
            FontId::monospace(9.8),
            Color32::from_rgb(255, 210, 70),
        );
    } else if ws.pending_trace_start.is_some() {
        painter.text(
            rect.left_top() + Vec2::new(8.0, 6.0),
            Align2::LEFT_TOP,
            "SOLDER BRIDGE ACTIVE [ESC CANCEL]",
            FontId::monospace(9.8),
            Color32::from_rgb(150, 225, 255),
        );
    }

    // Blender-style 3D Orientation Axis Gizmo in top-right of viewport
    paint_3d_axis_gizmo(&painter, rect, &cam_snapshot);

    // Crisp CAD telemetry strip in bottom-left of viewport
    let grid_str = cursor_plane_hit
        .filter(|h| h.x.abs() <= half_x && h.z.abs() <= half_z)
        .map(|h| {
            let (hx, hz) = snap_perfboard_hole_coords(h, cols, rows);
            format!(
                "PAD [{hx:+03},{hz:+03}] ({:.1},{:.1}mm)",
                hx as f32 * 2.54,
                hz as f32 * 2.54
            )
        })
        .unwrap_or_else(|| "PAD [---,---]".to_string());
    let tool_str = match ws.tool_mode {
        ToolMode::Select => "SELECT",
        ToolMode::Use => "USE",
        ToolMode::Wire => "WIRE",
        ToolMode::Solder => "SOLDER",
    };
    let side_str = if is_bottom_win {
        "BOT 2D"
    } else if view_from_below {
        "BOT"
    } else {
        "TOP"
    };
    let zoom_info = if cam_snapshot.orthographic {
        format!("SCALE {:.1}x", 0.048 / cam_snapshot.ortho_half_h.max(0.001))
    } else {
        format!("CAM {:.0}mm", cam_snapshot.distance * 1000.0)
    };
    painter.text(
        rect.left_bottom() + Vec2::new(8.0, -6.0),
        Align2::LEFT_BOTTOM,
        format!(
            "{grid_str}  |  SIDE: {side_str}  |  GRID {cols}x{rows} (2.54mm)  |  {zoom_info}  |  MODE: {tool_str}",
        ),
        FontId::monospace(9.8),
        Color32::from_rgba_unmultiplied(178, 186, 200, 215),
    );

    if ws.dragging_comp_asset.is_some() {
        painter.rect_stroke(
            rect.shrink(1.0),
            2.0,
            Stroke::new(1.5, theme::ACCENT_HOVER),
            egui::StrokeKind::Inside,
        );
    }

    if let Some(target) = &hovered_snapshot {
        match target {
            PickTarget::BoardPin { pin_id, .. } => {
                if let Some(board) = registry.board(&project.scene.board_id)
                    && let Some(pin) = board.find_pin(*pin_id)
                {
                    let lvl = sim
                        .pin_states
                        .get(pin_id)
                        .map(|s| s.level * board.power.logic_v)
                        .unwrap_or(0.0);
                    response.on_hover_ui_at_pointer(|ui| {
                        ui.monospace(format!("{} [ID {}] | {:.2}V", pin.name, pin.id, lvl));
                        ui.small(pin.functions.join(" / "));
                    });
                }
            }
            PickTarget::ComponentPin {
                instance_id,
                pin_id,
                ..
            } => {
                if let Some(inst) = project
                    .scene
                    .components
                    .iter()
                    .find(|c| c.instance_id == *instance_id)
                    && let Some(def) = registry.component(&inst.comp_id)
                    && let Some(cp) = def.find_pin(pin_id)
                {
                    response.on_hover_ui_at_pointer(|ui| {
                        ui.monospace(format!("{} :: {}", inst.label, cp.name));
                    });
                }
            }
            PickTarget::ComponentBody { instance_id, .. } => {
                if let Some(inst) = project
                    .scene
                    .components
                    .iter()
                    .find(|c| c.instance_id == *instance_id)
                {
                    response.on_hover_ui_at_pointer(|ui| {
                        ui.monospace(format!("#{} {} ({})", inst.instance_id, inst.label, inst.comp_id));
                    });
                }
            }
            PickTarget::Wire { wire_id, .. } => {
                if let Some(wire) = project.scene.wires.iter().find(|w| w.id == *wire_id) {
                    response.on_hover_ui_at_pointer(|ui| {
                        ui.monospace(format!(
                            "NET WIRE #{} [{} -> {}]",
                            wire.id,
                            fmt_endpoint(&wire.from),
                            fmt_endpoint(&wire.to)
                        ));
                    });
                }
            }
            PickTarget::SolderTrace { trace_id, .. } => {
                if let Some(tr) = project.scene.traces.iter().find(|t| t.id == *trace_id) {
                    response.on_hover_ui_at_pointer(|ui| {
                        let side = if tr.bottom_side { "BOT" } else { "TOP" };
                        ui.monospace(format!(
                            "SOLDER BRIDGE #{} [{side}] ({:+},{:+}) -> ({:+},{:+})",
                            tr.id, tr.from_hx, tr.from_hz, tr.to_hx, tr.to_hz
                        ));
                    });
                }
            }
        }
    }
}

fn paint_3d_axis_gizmo(painter: &egui::Painter, viewport_rect: Rect, camera: &OrbitCamera) {
    let center = Pos2::new(viewport_rect.right() - 34.0, viewport_rect.top() + 34.0);
    painter.circle_filled(center, 24.0, Color32::from_rgba_unmultiplied(20, 22, 26, 175));
    painter.circle_stroke(center, 24.0, Stroke::new(1.0, theme::BORDER_HAIRLINE));

    let view = camera.view_matrix();
    let axes = [
        (Vec3::X, Color32::from_rgb(235, 75, 75), "X"),
        (Vec3::Y, Color32::from_rgb(85, 215, 110), "Y"),
        (Vec3::Z, Color32::from_rgb(75, 145, 245), "Z"),
    ];
    let len = 17.0_f32;
    for (axis, col, lbl) in axes {
        let v = (view * axis.extend(0.0)).truncate();
        let end = Pos2::new(center.x + v.x * len, center.y - v.y * len);
        painter.line_segment([center, end], Stroke::new(1.6, col));
        painter.text(end, Align2::CENTER_CENTER, lbl, FontId::monospace(8.5), col);
    }
}

fn fmt_endpoint(ep: &WireEndpoint) -> String {
    match ep {
        WireEndpoint::BoardPin { pin_id } => format!("P{pin_id}"),
        WireEndpoint::ComponentPin { instance_id, pin_id } => format!("#{instance_id}:{pin_id}"),
        WireEndpoint::PerfboardHole { hx, hz } => format!("({hx:+},{hz:+})"),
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

fn draw_status_rect(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(7.0, 11.0), Sense::hover());
    ui.painter().rect_filled(rect, 1.0, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_layout_has_library_under_inspector() {
        let dock = create_default_dock_state();
        for tab in DockTab::ALL {
            assert!(
                dock.find_tab(&tab).is_some(),
                "default dock layout must include {tab:?}"
            );
        }

        let insp = dock.find_tab(&DockTab::Inspector).unwrap();
        let lib = dock.find_tab(&DockTab::Library).unwrap();
        assert_eq!(insp.surface, lib.surface);
        // Inspector and Library share the same Vertical split parent: Inspector is left/top child, Library is right/bottom child
        let parent = insp.node.parent().expect("Inspector has split parent");
        assert_eq!(Some(parent), lib.node.parent());
        assert!(dock.main_surface()[parent].is_vertical());
        assert_eq!(insp.node, parent.left());
        assert_eq!(lib.node, parent.right());
    }

    #[test]
    fn test_remove_and_insert_individual_tabs() {
        let mut ws = WorkspaceUi::default();

        ws.remove_tab(DockTab::Library);
        assert!(!ws.has_tab(DockTab::Library));
        assert!(ws.has_tab(DockTab::Inspector));
        assert!(ws.has_tab(DockTab::Outliner));

        ws.insert_tab(DockTab::Library);
        assert!(ws.has_tab(DockTab::Library));

        // Remove all tabs, then re-insert individually without panicking
        for tab in DockTab::ALL {
            ws.remove_tab(tab);
            assert!(!ws.has_tab(tab));
        }
        for tab in DockTab::ALL {
            ws.insert_tab(tab);
            assert!(ws.has_tab(tab));
        }
    }
}

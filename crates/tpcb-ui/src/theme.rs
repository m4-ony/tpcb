use egui::{Color32, Context, CornerRadius, Stroke, Style, Visuals};
use egui_dock::Style as DockStyle;

pub const BG_DARK: Color32 = Color32::from_rgb(0x1D, 0x1D, 0x1D);
pub const PANEL_BG: Color32 = Color32::from_rgb(0x2D, 0x2D, 0x2D);
pub const PANEL_HEADER: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x47, 0x72, 0xB3);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x5B, 0x89, 0xCC);
pub const PIN_FREE_GREEN: Color32 = Color32::from_rgb(0x42, 0xC8, 0x6A);
pub const PIN_USED_BLUE: Color32 = Color32::from_rgb(0x4D, 0x9E, 0xFF);
pub const PIN_CONFLICT_RED: Color32 = Color32::from_rgb(0xF0, 0x48, 0x48);
pub const PIN_POWER_ORANGE: Color32 = Color32::from_rgb(0xF2, 0x99, 0x38);

/// Applies the T-PCB Blender-inspired dark CAD theme (`#1D1D1D` BG, `#2D2D2D` Panels, `#4772B3` Accent).
pub fn apply_blender_theme(ctx: &Context) {
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.panel_fill = PANEL_BG;
    visuals.window_fill = PANEL_BG;
    visuals.extreme_bg_color = BG_DARK;
    visuals.faint_bg_color = Color32::from_rgb(0x25, 0x25, 0x25);
    visuals.code_bg_color = Color32::from_rgb(0x18, 0x18, 0x1A);

    visuals.selection.bg_fill = ACCENT_BLUE;
    visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(225, 238, 255));

    visuals.widgets.noninteractive.bg_fill = PANEL_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x3C, 0x3C, 0x3C));
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(215, 218, 222));

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x38, 0x38, 0x38);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x34, 0x34, 0x34);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x48, 0x48, 0x48));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(225, 228, 232));
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = ACCENT_HOVER;
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x46, 0x4D, 0x57);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x78, 0xA2, 0xE2));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

    visuals.widgets.active.bg_fill = ACCENT_BLUE;
    visuals.widgets.active.weak_bg_fill = ACCENT_BLUE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(4);

    let mut style = Style {
        visuals,
        ..Style::default()
    };
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    ctx.set_global_style(style);
}

pub fn build_dock_style(egui_style: &Style) -> DockStyle {
    let mut style = DockStyle::from_egui(egui_style);
    style.tab_bar.bg_fill = PANEL_HEADER;
    style.tab.active.bg_fill = PANEL_BG;
    style.tab.inactive.bg_fill = PANEL_HEADER;
    style.tab.focused.bg_fill = PANEL_BG;
    style.separator.width = 2.0;
    style.separator.color_idle = BG_DARK;
    style.separator.color_hovered = ACCENT_BLUE;
    style.separator.color_dragged = ACCENT_HOVER;
    style
}

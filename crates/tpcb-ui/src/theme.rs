use std::collections::BTreeMap;
use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, Style, TextStyle,
    Ui, Visuals,
};
use egui_dock::Style as DockStyle;

pub const BG_DARK: Color32 = Color32::from_rgb(0x14, 0x15, 0x17);
pub const PANEL_BG: Color32 = Color32::from_rgb(0x1E, 0x20, 0x24);
pub const PANEL_HEADER: Color32 = Color32::from_rgb(0x17, 0x18, 0x1B);
pub const BORDER_HAIRLINE: Color32 = Color32::from_rgb(0x2E, 0x31, 0x38);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x3A, 0x66, 0xA8);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x4B, 0x7B, 0xC2);
pub const PIN_FREE_GREEN: Color32 = Color32::from_rgb(0x3E, 0xC2, 0x66);
pub const PIN_USED_BLUE: Color32 = Color32::from_rgb(0x4D, 0x9E, 0xFF);
pub const PIN_CONFLICT_RED: Color32 = Color32::from_rgb(0xEE, 0x46, 0x46);
pub const PIN_POWER_ORANGE: Color32 = Color32::from_rgb(0xEB, 0x94, 0x34);

/// Applies a compact, angular Power-User CAD/EDA theme (10-11.5pt fonts, 2px bevel radius, 1px borders).
pub fn apply_blender_theme(ctx: &Context) {
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.panel_fill = PANEL_BG;
    visuals.window_fill = PANEL_BG;
    visuals.window_corner_radius = CornerRadius::same(2);
    visuals.menu_corner_radius = CornerRadius::same(2);
    visuals.window_stroke = Stroke::new(1.0, BORDER_HAIRLINE);
    visuals.extreme_bg_color = BG_DARK;
    visuals.faint_bg_color = Color32::from_rgb(0x19, 0x1B, 0x1F);
    visuals.code_bg_color = Color32::from_rgb(0x13, 0x14, 0x17);
    visuals.striped = true;

    visuals.selection.bg_fill = ACCENT_BLUE;
    visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(220, 234, 252));

    let r2 = CornerRadius::same(2);

    visuals.widgets.noninteractive.bg_fill = PANEL_BG;
    visuals.widgets.noninteractive.weak_bg_fill = PANEL_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(198, 203, 212));
    visuals.widgets.noninteractive.corner_radius = r2;

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x28, 0x2B, 0x31);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x24, 0x27, 0x2C);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x36, 0x3A, 0x42));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(214, 218, 226));
    visuals.widgets.inactive.corner_radius = r2;

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x34, 0x39, 0x42);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x30, 0x35, 0x3E);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = r2;

    visuals.widgets.active.bg_fill = ACCENT_BLUE;
    visuals.widgets.active.weak_bg_fill = ACCENT_BLUE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = r2;

    visuals.widgets.open.bg_fill = Color32::from_rgb(0x2E, 0x33, 0x3B);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(0x2A, 0x2F, 0x36);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT_BLUE);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.corner_radius = r2;

    let text_styles = BTreeMap::from([
        (TextStyle::Heading, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(11.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(10.8, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(10.5, FontFamily::Monospace)),
        (TextStyle::Small, FontId::new(9.8, FontFamily::Proportional)),
    ]);

    let mut style = Style {
        visuals,
        text_styles,
        ..Style::default()
    };
    style.spacing.item_spacing = egui::vec2(4.0, 2.5);
    style.spacing.button_padding = egui::vec2(5.0, 2.0);
    style.spacing.interact_size = egui::vec2(24.0, 17.0);
    style.spacing.indent = 12.0;
    style.spacing.window_margin = Margin::same(6);
    style.spacing.menu_margin = Margin::same(4);
    ctx.set_global_style(style);
}

pub fn build_dock_style(egui_style: &Style) -> DockStyle {
    let mut style = DockStyle::from_egui(egui_style);
    style.tab_bar.bg_fill = PANEL_HEADER;
    style.tab_bar.height = 20.0;
    style.tab_bar.hline_color = BORDER_HAIRLINE;
    style.tab.active.bg_fill = PANEL_BG;
    style.tab.active.corner_radius = CornerRadius::same(2);
    style.tab.inactive.bg_fill = PANEL_HEADER;
    style.tab.inactive.corner_radius = CornerRadius::same(2);
    style.tab.focused.bg_fill = PANEL_BG;
    style.tab.focused.corner_radius = CornerRadius::same(2);
    style.tab.hovered.bg_fill = Color32::from_rgb(0x26, 0x29, 0x30);
    style.tab.hovered.corner_radius = CornerRadius::same(2);
    style.separator.width = 1.0;
    style.separator.color_idle = Color32::from_rgb(0x10, 0x11, 0x13);
    style.separator.color_hovered = ACCENT_BLUE;
    style.separator.color_dragged = ACCENT_HOVER;
    style
}

pub fn section_header(ui: &mut Ui, label: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(label)
            .font(FontId::new(10.0, FontFamily::Monospace))
            .strong()
            .color(Color32::from_rgb(138, 150, 170)),
    );
    ui.separator();
}

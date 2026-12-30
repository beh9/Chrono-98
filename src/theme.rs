//! Palette roles, fonts and common egui styling used by all theme families.
use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, FontId, RichText, Rounding, Stroke,
    Ui, Visuals,
};
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub const DISPLAY_FONT: &str = "cyber_display";

pub fn display_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(DISPLAY_FONT.into()))
}

pub fn mono_font(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn body_font(size: f32) -> FontId {
    FontId::proportional(size)
}

#[derive(Clone, PartialEq)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_2: Color32,
    pub surface_deep: Color32,
    pub border: Color32,
    pub border_bright: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub primary: Color32,
    pub primary_fg: Color32,
    pub secondary: Color32,
    pub danger: Color32,
    pub wait: Color32,
    pub success: Color32,
}

pub fn heading(ui: &mut Ui, text: &str, t: &Palette) {
    ui.label(
        RichText::new(text)
            .font(mono_font(12.))
            .strong()
            .color(t.primary),
    );
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8;
    let al = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

pub fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

// egui clones owned font bytes for each scale and again for the glyph
// rasterizer. Share one copy of the same files for the life of the app.
static SYSTEM_FONTS: LazyLock<BTreeMap<&str, Vec<u8>>> = LazyLock::new(|| {
    [
        (DISPLAY_FONT, "Supplemental/DIN Alternate Bold.ttf"),
        ("sf_mono", "SFNSMono.ttf"),
        ("sf_pro", "SFNS.ttf"),
        ("ruthless_serif", "Supplemental/Georgia Bold.ttf"),
        ("ruthless_condensed", "Supplemental/DIN Condensed Bold.ttf"),
        ("ruthless_label", "Supplemental/Arial Bold.ttf"),
        ("ruthless_small", "Supplemental/Arial Narrow Bold.ttf"),
    ]
    .into_iter()
    .filter_map(|(name, path)| {
        let bytes = std::fs::read(format!("/System/Library/Fonts/{path}")).ok()?;
        Some((name, bytes))
    })
    .collect()
});

pub fn configure_fonts(ctx: &Context) {
    // Both themes use custom sizes. Rasterize the glyphs we draw instead
    // of filling the atlas with egui's default text styles at every scale.
    ctx.options_mut(|options| options.preload_font_glyphs = false);
    let mut fonts = FontDefinitions::default();
    for (&name, bytes) in SYSTEM_FONTS.iter() {
        let mut font = FontData::from_static(bytes);
        // DIN Condensed has unusually deep space below its capitals.
        if name == "ruthless_condensed" {
            font.tweak.y_offset_factor = 0.21;
        }
        fonts.font_data.insert(name.into(), font);
    }
    for (name, family) in [
        ("sf_mono", FontFamily::Monospace),
        ("sf_pro", FontFamily::Proportional),
    ] {
        if SYSTEM_FONTS.contains_key(name) {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.into());
        }
    }
    for name in [
        DISPLAY_FONT,
        "ruthless_serif",
        "ruthless_label",
        "ruthless_small",
        "ruthless_condensed",
    ] {
        let mut stack = fonts.families[&FontFamily::Proportional].clone();
        if SYSTEM_FONTS.contains_key(name) {
            stack.insert(0, name.into());
        }
        fonts.families.insert(FontFamily::Name(name.into()), stack);
    }
    ctx.set_fonts(fonts);
}

pub fn apply_visuals(ctx: &Context, t: &Palette) {
    let mut v = Visuals::dark();
    v.panel_fill = t.bg;
    v.window_fill = t.surface;
    v.window_stroke = Stroke::new(1.0_f32, t.border_bright);
    v.window_rounding = Rounding::ZERO;
    v.extreme_bg_color = t.surface_deep;
    v.faint_bg_color = t.surface_2;
    v.override_text_color = Some(t.text);

    v.widgets.noninteractive.bg_fill = t.surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text);
    v.widgets.noninteractive.rounding = Rounding::ZERO;

    v.widgets.inactive.bg_fill = t.surface_2;
    v.widgets.inactive.weak_bg_fill = t.surface_2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text);
    v.widgets.inactive.rounding = Rounding::ZERO;

    v.widgets.hovered.bg_fill = lerp_color(t.surface_2, t.primary, 0.07);
    v.widgets.hovered.weak_bg_fill = lerp_color(t.surface_2, t.primary, 0.07);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.secondary);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, t.primary);
    v.widgets.hovered.rounding = Rounding::ZERO;

    v.widgets.active.bg_fill = lerp_color(t.surface_2, t.primary, 0.14);
    v.widgets.active.weak_bg_fill = lerp_color(t.surface_2, t.primary, 0.14);
    v.widgets.active.bg_stroke = Stroke::new(1.5_f32, t.primary);
    v.widgets.active.fg_stroke = Stroke::new(1.5_f32, t.primary);
    v.widgets.active.rounding = Rounding::ZERO;

    v.widgets.open.bg_fill = t.surface_2;
    v.widgets.open.weak_bg_fill = t.surface_2;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, t.secondary);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, t.primary);
    v.widgets.open.rounding = Rounding::ZERO;

    v.selection.bg_fill = with_alpha(t.secondary, 55);
    v.selection.stroke = Stroke::new(1.0_f32, t.secondary);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v.clone());
    ctx.set_visuals(v);
}

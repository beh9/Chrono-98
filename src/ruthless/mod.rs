//! A 1998 corporate console. The original textures, sprites, portraits and audio
//! are embedded in the program. No path to a game installation is needed.
mod city;
mod console;
mod controls;
mod display;
mod widgets;

pub(crate) use controls::setting;

use crate::controller::Action;
use crate::model::{Corporation, RuthlessSettings};
use crate::theme::{heading, lerp_color as mix, with_alpha, Palette};
use crate::view::{Mode, View};
use egui::util::cache::CacheTrait;
use egui::{
    pos2, vec2, Align2, Color32 as Color, Context, FontFamily, FontId, Painter, Rect, RichText,
    Sense, TextureFilter, TextureHandle, TextureId, TextureOptions, Ui, Vec2,
};
use std::collections::HashMap;
use std::time::Duration;

const fn rgb(hex: u32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::from_rgb(r, g, b)
}

pub(crate) fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ruthless_serif".into()))
}

pub(crate) fn condensed(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ruthless_condensed".into()))
}

fn label(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ruthless_label".into()))
}

fn small(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ruthless_small".into()))
}

struct Skin {
    id: Corporation,
    accent: Color,
    banner: &'static [u8],
    portrait: &'static [u8],
}

macro_rules! png {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/ruthless/ui/", $name, ".png"))
    };
}

impl Skin {
    // A single definition per corporation gives each PNG one stable address
    // for the texture cache, including builds with multiple codegen units.
    fn get(id: Corporation) -> &'static Self {
        macro_rules! skin {
            ($id:ident, $accent:literal, $banner:literal, $portrait:literal) => {
                Skin {
                    id: Corporation::$id,
                    accent: rgb($accent),
                    banner: png!($banner),
                    portrait: png!($portrait),
                }
            };
        }
        static SKINS: [Skin; Corporation::ALL.len()] = [
            skin!(Clockwork, 0xffce66, "mfd yellow clocks", "por talent m1"),
            skin!(Techno, 0x63ddff, "mfd blue computer", "por whiz w3"),
            skin!(Fire, 0xff7652, "mfd red energy", "por ruthless m1"),
            skin!(Organic, 0x9de071, "mfd green bio", "por sales w2"),
            skin!(Medieval, 0xda9eff, "mfd purp medieval", "por connect m3"),
            skin!(Industry, 0xff9952, "mfd orange rust", "por init w2"),
            skin!(Evil, 0xf29aaf, "mfd grey evil", "por evil"),
            skin!(Startup, 0xf4c398, "mfd brown start-up", "por banker w1"),
        ];
        let skin = &SKINS[id as usize];
        debug_assert_eq!(skin.id, id);
        skin
    }

    fn banner(&self, p: &Painter, rect: Rect, strength: u8) {
        let id = art(p.ctx(), self.id.name(), self.banner);
        p.image(
            id,
            rect,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color::from_white_alpha(strength),
        );
    }

    // Image, share of the title panel, and focal point in source pixels.
    fn masthead_art(&self) -> (&'static [u8], f32, Vec2) {
        use Corporation::*;
        match self.id {
            Clockwork => (png!("end of game illustration"), 1., vec2(450., 150.)),
            Techno => (png!("illustration 13&14&30"), 0.40, vec2(109., 82.)),
            Fire => (png!("illustration 37"), 0.42, vec2(106., 86.)),
            Organic => (png!("illustration 40"), 0.45, vec2(119., 78.)),
            Medieval => (png!("illustration 41"), 0.46, vec2(117., 80.)),
            Industry => (png!("illustration 38"), 0.49, vec2(118., 87.)),
            Evil => (png!("illustration 7"), 0.45, vec2(110., 86.)),
            Startup => (png!("illustration 8"), 0.43, vec2(113., 81.)),
        }
    }

    fn masthead(&self, p: &Painter, rect: Rect) {
        if !rect.is_positive() {
            return;
        }
        let (bytes, share, focus) = self.masthead_art();
        let texture = texture(p.ctx(), self.id.name(), bytes);
        let size = texture.size_vec2();
        let show_title = rect.width() >= 160.;
        let share = if show_title { share } else { 1. };
        let (_, dest) = rect.split_left_right_at_fraction(1. - share);
        let uv = artwork_uv(dest, size, focus / size);
        if !show_title {
            p.image(texture.id(), rect, uv, Color::WHITE);
            return;
        }

        // Fade the corporation illustration into the dimmed banner.
        p.rect_filled(rect, 0., Color::from_black_alpha(214));
        const FADE: f32 = 0.38;
        let (fade, solid) = dest.split_left_right_at_fraction(FADE);
        let (fade_uv, solid_uv) = uv.split_left_right_at_fraction(FADE);
        let mut mesh = egui::Mesh::with_texture(texture.id());
        mesh.add_rect_with_uv(fade, fade_uv, Color::WHITE);
        for vertex in &mut mesh.vertices {
            if vertex.pos.x == fade.left() {
                vertex.color = Color::TRANSPARENT;
            }
        }
        mesh.add_rect_with_uv(solid, solid_uv, Color::WHITE);
        p.add(mesh);
        title_card(p, rect);
    }

    fn portrait(&self, p: &Painter, rect: Rect) {
        let texture = texture(p.ctx(), self.id.name(), self.portrait);
        let uv = artwork_uv(rect, texture.size_vec2(), Vec2::splat(0.5));
        p.image(texture.id(), rect, uv, Color::WHITE);
    }
}

/// Keep the original lettering intact. Only the surrounding circuitry fades
/// into the corporation illustration on the right.
fn title_card(p: &Painter, mast: Rect) {
    const NAME: &str = "Ruthless.com title card";
    let ctx = p.ctx();
    let image = cached_texture(ctx, ArtKey::Layout(egui::Id::new(NAME)), || {
        ctx.load_texture(
            NAME,
            decode_png(png!("Shell main logo")),
            TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)),
        )
    });
    let source = image.size_vec2();
    let scale = (mast.width() * 0.74 / source.x).min(mast.height() / source.y);
    let size = source * scale;
    // Trim the empty left margin so the wordmark aligns with the panel below.
    let rect = Rect::from_min_size(mast.left_center() - vec2(size.x * 0.04, size.y * 0.5), size);
    let mut mesh = egui::Mesh::with_texture(image.id());
    // Lettering in the source spans x = 75..623 and y = 44..145.
    for (top, bottom) in [(0., 0.2), (0.2, 0.8), (0.8, 1.)] {
        for (left, right) in [(0., 0.86), (0.86, 1.)] {
            let uv = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
            let dest = Rect::from_min_max(
                rect.lerp_inside(uv.min.to_vec2()),
                rect.lerp_inside(uv.max.to_vec2()),
            );
            mesh.add_rect_with_uv(dest, uv, Color::WHITE);
        }
    }
    for vertex in &mut mesh.vertices {
        if vertex.uv.x == 1. || vertex.uv.y == 0. || vertex.uv.y == 1. {
            vertex.color = Color::TRANSPARENT;
        }
    }
    p.with_clip_rect(mast).add(mesh);
}

/// Fill the panel without stretching the artwork. Keep the focal point in view.
fn artwork_uv(panel: Rect, size: Vec2, focus: Vec2) -> Rect {
    let ratio = panel.aspect_ratio() * size.y / size.x;
    let span = vec2(ratio.min(1.), ratio.recip().min(1.));
    let half = span * 0.5;
    let center = focus.clamp(half, Vec2::splat(1.) - half);
    Rect::from_center_size(center.to_pos2(), span)
}

fn art(ctx: &Context, name: &'static str, bytes: &'static [u8]) -> TextureId {
    texture(ctx, name, bytes).id()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ArtKey {
    Layout(egui::Id),
    Effect(&'static str),
}

// Keep the full layout warm while pinned so expanding doesn't decode PNGs
// or generate a skyline mid-animation. One-shot effects can always expire.
#[derive(Default)]
struct Artwork {
    textures: HashMap<ArtKey, (TextureHandle, bool)>,
    keep_full_layout: bool,
}

impl CacheTrait for Artwork {
    fn update(&mut self) {
        let keep = std::mem::take(&mut self.keep_full_layout);
        self.textures.retain(|key, (_, used)| {
            std::mem::take(used) || (keep && matches!(key, ArtKey::Layout(_)))
        });
    }

    fn len(&self) -> usize {
        self.textures.len()
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

fn cached_texture(
    ctx: &Context,
    key: ArtKey,
    load: impl FnOnce() -> TextureHandle,
) -> TextureHandle {
    let cached = ctx.memory_mut(|m| {
        let (texture, used) = m.caches.cache::<Artwork>().textures.get_mut(&key)?;
        *used = true;
        Some(texture.clone())
    });
    cached.unwrap_or_else(|| {
        let handle = load();
        ctx.memory_mut(|m| {
            m.caches
                .cache::<Artwork>()
                .textures
                .insert(key, (handle.clone(), true));
        });
        handle
    })
}

fn texture(ctx: &Context, name: &'static str, bytes: &'static [u8]) -> TextureHandle {
    let key = egui::Id::new(("ruthless.png", name, bytes.as_ptr()));
    cached_texture(ctx, ArtKey::Layout(key), || load_png(ctx, name, bytes))
}

fn decode_png(bytes: &[u8]) -> egui::ColorImage {
    let data = eframe::icon_data::from_png_bytes(bytes).expect("embedded Ruthless artwork");
    egui::ColorImage::from_rgba_unmultiplied(
        [data.width as usize, data.height as usize],
        &data.rgba,
    )
}

fn load_png(ctx: &Context, name: &'static str, bytes: &[u8]) -> TextureHandle {
    ctx.load_texture(
        name,
        decode_png(bytes),
        TextureOptions {
            magnification: TextureFilter::Nearest,
            ..TextureOptions::LINEAR
        },
    )
}

pub fn palette(id: Corporation) -> Palette {
    let accent = Skin::get(id).accent;
    let steel = |c, tint| mix(rgb(c), accent, tint);
    Palette {
        bg: rgb(0x090a0c),
        surface: steel(0x111519, 0.045),
        surface_2: steel(0x1d2126, 0.08),
        surface_deep: steel(0x05080c, 0.012),
        border: steel(0x2c3235, 0.12),
        border_bright: steel(0x606569, 0.18),
        text: rgb(0xfff6e4),
        text_muted: steel(0xb2b9bd, 0.12),
        primary: accent,
        primary_fg: rgb(0x15100d),
        secondary: if matches!(id, Corporation::Techno | Corporation::Organic) {
            rgb(0xffcd7b)
        } else {
            rgb(0x71e3ce)
        },
        danger: if matches!(id, Corporation::Fire | Corporation::Evil) {
            rgb(0xd69bf5)
        } else {
            rgb(0xff827e)
        },
        wait: if matches!(id, Corporation::Techno) {
            rgb(0xa9e486)
        } else {
            rgb(0x96baff)
        },
        success: rgb(0x9be08c),
    }
}

pub fn show(ctx: &Context, view: View<'_>) -> Option<Action> {
    if matches!(view.mode, Mode::Full) {
        // The wall clock in the title bar changes once a minute.
        let until_next_minute = 60_000 - view.now_ms.rem_euclid(60_000);
        ctx.request_repaint_after(Duration::from_millis(until_next_minute as u64));
    } else {
        ctx.memory_mut(|m| m.caches.cache::<Artwork>().keep_full_layout = true);
    }
    let time = if view.config.ruthless.motion {
        ctx.input(|i| i.time) as f32
    } else {
        0.0
    };
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(view.palette.bg))
        .show(ctx, |ui| {
            let skin = Skin::get(view.config.ruthless.corporation);
            match view.mode {
                Mode::Full => console::full(ui, view, skin, time),
                Mode::Pinned => console::pinned(ui, view),
                Mode::Transition {
                    expanded_size,
                    compact_size,
                    ..
                } => {
                    console::transition(ui, view, skin, expanded_size, compact_size, time);
                    None
                }
            }
        })
        .inner
}

/// Keep the shared editor's fields, focus handling and layout. Its local
/// visuals also apply to the in-place editors used by egui's drag values.
pub fn settings_chrome(
    ui: &mut Ui,
    corporation: Corporation,
    dialog: Rect,
    t: &Palette,
    header: bool,
) {
    let p = ui.painter();
    p.rect_filled(dialog, 0., t.surface);
    p.rect_stroke(dialog.shrink(4.), 0., (1., t.border));
    if header {
        let r = Rect::from_min_size(dialog.min + vec2(5., 5.), vec2(dialog.width() - 10., 54.));
        Skin::get(corporation).banner(p, r, 130);
        p.rect_filled(r, 0., Color::from_black_alpha(90));
        p.hline(r.x_range(), r.bottom(), (1., with_alpha(t.primary, 90)));
    }
    controls::group(ui, |keys| keys.frame(dialog, t.primary));
    let v = ui.visuals_mut();
    v.widgets.inactive.bg_fill = t.surface_deep;
    v.widgets.inactive.weak_bg_fill = t.surface_deep;
    v.widgets.inactive.bg_stroke.color = t.border_bright;
    v.widgets.inactive.fg_stroke.color = t.primary;
    v.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.55 };
    v.slider_trailing_fill = true;
}

pub fn appearance(ui: &mut Ui, s: &mut RuthlessSettings, t: &Palette) {
    heading(ui, "CORPORATION", t);
    ui.add_space(4.);
    let w = ui.available_width();
    let height = if w >= 480. {
        100.
    } else if w < 220. {
        282.
    } else {
        166.
    };
    let (r, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    if let Some(c) = picker(ui, r, s.corporation, true) {
        s.corporation = c;
    }
    ui.add_space(5.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.;
        controls::checkbox(ui, &mut s.scanlines, "CRT scanlines", t);
        controls::checkbox(ui, &mut s.motion, "Animations", t);
        if w < 420. {
            ui.end_row();
        }
        controls::checkbox(ui, &mut s.news_art, "News artwork", t);
    });
    ui.add_space(4.);
    ui.horizontal_wrapped(|ui| {
        heading(ui, "CITY UPGRADES", t);
        ui.label(RichText::new("Minutes worked").color(t.text_muted));
        if w < 500. {
            ui.end_row();
        }
        let gap = ui.spacing().item_spacing.x;
        let available = ui.available_size_before_wrap().x;
        let columns = if available < 280. { 2 } else { 4 };
        let field_width = ((available + gap) / columns as f32 - gap).floor();
        for index in 0..s.upgrade_minutes.len() {
            if index > 0 && index % columns == 0 {
                ui.end_row();
            }
            upgrade_input(ui, s, index, field_width);
        }
    });
}

fn upgrade_input(ui: &mut Ui, s: &mut RuthlessSettings, index: usize, width: f32) {
    let id = ui.make_persistent_id(("upgrade_minutes", index));
    let pending = ui.data_mut(|data| data.remove_temp::<String>(id));
    let editing = pending.is_some();
    let mut text = pending.unwrap_or_else(|| {
        let mut value = format!("{:.2}", s.upgrade_minutes[index]);
        if value.ends_with('0') {
            value.pop();
        }
        value
    });
    let padding = ui.spacing().button_padding;
    let mut field = egui::TextEdit::singleline(&mut text)
        .id(id)
        .font(ui.style().drag_value_text_style.clone())
        .horizontal_align(egui::Align::Center)
        .vertical_align(egui::Align::Center)
        .margin(padding)
        .desired_width(width - padding.x * 2.)
        .min_size(vec2(width, 24.))
        .show(ui);
    // A double click would otherwise select just one side of the decimal point.
    if field.response.gained_focus() || field.response.double_clicked() {
        field
            .state
            .cursor
            .set_range(Some(egui::text::CursorRange::select_all(&field.galley)));
        field.state.store(ui.ctx(), id);
    }
    // Keep partial numbers local until Enter, Tab or a click elsewhere. Typing
    // the first digit of a later upgrade must not move the earlier ones.
    if editing || field.response.changed() {
        if field.response.lost_focus() {
            if let Ok(minutes) = text.trim().parse() {
                s.set_upgrade(index, minutes);
            }
        } else if ui.memory(|m| m.has_focus(id)) {
            ui.data_mut(|data| data.insert_temp(id, text));
        }
    }
    field.response.on_hover_text(format!(
        "Upgrade {} after this many minutes of work. Enter 2.5 for 2 minutes 30 seconds.",
        index + 1
    ));
}

/// Shared between the home screen and the settings editor.
fn picker(ui: &mut Ui, r: Rect, selected: Corporation, compact: bool) -> Option<Corporation> {
    let columns = if r.width() < 220. {
        1
    } else if compact && r.width() >= 480. {
        4
    } else {
        2
    };
    let compact = compact || columns == 1;
    let rows = Corporation::ALL.len() / columns;
    let gap = if compact { 6. } else { 9. };
    let size = vec2(
        (r.width() + gap) / columns as f32 - gap,
        (r.height() + gap) / rows as f32 - gap,
    );
    let mut choice = None;
    let p = ui.painter();
    // Paint all eight backplates, then the artwork and finally the legends.
    // This also lets the medallions share a single draw call.
    let cards = Corporation::ALL.map(|corp| {
        let i = corp as usize;
        let origin = r.min
            + vec2(
                (i % columns) as f32 * (size.x + gap),
                (i / columns) as f32 * (size.y + gap),
            );
        let rect = Rect::from_min_size(origin, size);
        let skin = Skin::get(corp);
        let response = ui
            .interact(rect, ui.id().with(("picker", corp)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected == corp,
                corp.name(),
            )
        });
        if response.clicked() {
            choice = Some(corp);
        }
        let active = selected == corp;
        let color = skin.accent;
        let hover = response.hovered() || response.has_focus();
        let down = response.is_pointer_button_down_on();
        let edge = if hover {
            mix(color, Color::WHITE, 0.5)
        } else if active {
            color
        } else {
            mix(rgb(0x18242c), color, 0.32)
        };
        let rect = p.round_rect_to_pixels(rect);
        p.rect(
            rect,
            0.,
            rgb(0x05070a),
            (if active { 2. } else { 1. }, edge),
        );
        let card = rect.shrink(3.);
        let portrait_w = if compact {
            card.height().min(card.width() * 0.32)
        } else {
            (card.height() * 0.97).min(card.width() * 0.49)
        };
        let face = Rect::from_min_size(card.min, vec2(portrait_w, card.height()));
        let name = Rect::from_min_max(face.right_top(), card.max);
        (skin, face, name, edge, active || hover, down)
    });
    for &(skin, face, name, _, lit, _) in &cards {
        // Crop the banner in UV space. The card needs no extra painter clip.
        let uv = Rect::from_min_max(pos2(0., 0.), pos2((name.aspect_ratio() * 0.25).min(1.), 1.));
        p.image(
            art(p.ctx(), skin.id.name(), skin.banner),
            name,
            uv,
            Color::from_gray(if lit { 76 } else { 56 }),
        );
        skin.portrait(p, face);
    }
    let mut emblems = (!compact).then(|| controls::shell(p));
    for (skin, face, name, edge, lit, down) in cards {
        let color = skin.accent;
        if lit {
            p.rect_filled(name, 0., with_alpha(color, if down { 28 } else { 8 }));
        } else {
            p.rect_filled(face, 0., Color::from_black_alpha(32));
        }
        p.vline(face.right(), face.y_range(), (1., edge));
        let center = name.center() + vec2(0., if down { 1. } else { 0. });
        let font = if compact {
            small(15.0_f32.min(name.width() * 0.22))
        } else {
            condensed(23.0_f32.min(name.width() * 0.26))
        };
        let mut at = center;
        if let Some(mesh) = &mut emblems {
            let size = (name.height() * 0.47).min(name.width() * 0.7).min(52.);
            controls::emblem(
                mesh,
                Rect::from_center_size(center - vec2(0., 15.), Vec2::splat(size)),
                skin.id,
            );
            at.y += size * 0.5 + 5.;
        }
        widgets::shadow_text(
            p,
            at,
            Align2::CENTER_CENTER,
            skin.id.name(),
            font,
            if lit { color } else { rgb(0xfff4da) },
        );
        if skin.id == selected {
            p.rect_filled(
                Rect::from_min_size(name.left_bottom() - vec2(0., 2.), vec2(name.width(), 2.)),
                0.,
                color,
            );
        }
    }
    if let Some(mesh) = emblems {
        p.add(mesh);
    }
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corporations_have_distinct_mastheads_that_keep_the_subject_in_frame() {
        let mut images = std::collections::HashSet::new();
        for corp in Corporation::ALL {
            let (bytes, share, focus) = Skin::get(corp).masthead_art();
            let image = eframe::icon_data::from_png_bytes(bytes).unwrap();
            assert!(images.insert(image.rgba), "Duplicate masthead for {corp:?}");
            let size = vec2(image.width as f32, image.height as f32);
            let focus = focus / size;
            for width in [108., 160. * share, 212. * share, 324. * share, 344. * share] {
                let panel = Rect::from_min_size(pos2(0., 0.), vec2(width, 78.));
                let uv = artwork_uv(panel, size, focus);
                assert!(Rect::from_x_y_ranges(0.0..=1., 0.0..=1.).contains_rect(uv));
                assert!(uv.contains(focus.to_pos2()), "{corp:?} at {width}");
                let crop = uv.size() * size;
                assert!((crop.x / crop.y - panel.aspect_ratio()).abs() < 0.001);
            }
        }
    }
}

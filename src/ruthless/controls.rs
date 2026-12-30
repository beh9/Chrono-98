//! The shell, dialogue and orders controls share the game's static sprite states.
//! See examples/prepare_ruthless_ui.rs for the layout of the two small atlases.
use super::{art, condensed, label, mix, rgb, small, Color, Corporation};
use crate::controller::Action;
use egui::{pos2, vec2, FontId, Mesh, Painter, Rect, Response, Sense, TextureId, Ui, Vec2};

const CONTROLS: &[u8] = include_bytes!("../../assets/ruthless/ui/Controls.png");

fn controls(p: &Painter) -> TextureId {
    art(p.ctx(), "Ruthless.com controls", CONTROLS)
}

fn uv(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y) / 256., vec2(w, h) / 256.)
}

// Row order in the original button and arrow sheets.
#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Up,
    Highlight,
    Down,
    Disabled,
}

impl State {
    fn of(response: &Response) -> Self {
        if !response.enabled() {
            Self::Disabled
        } else if response.is_pointer_button_down_on() {
            Self::Down
        } else if response.hovered() || response.has_focus() {
            Self::Highlight
        } else {
            Self::Up
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Key {
    Primary(Color),
    Plain,
    Stop,
}

impl Key {
    fn colours(self, state: State) -> (Color, Color, Color) {
        if state == State::Disabled {
            return (rgb(0x43484a), rgb(0x2e3638), rgb(0xf4eee1));
        }
        let (base, edge, legend) = match self {
            Key::Primary(c) => (c, c, rgb(0x15100c)),
            Key::Plain => (rgb(0x49717b), rgb(0x46818b), rgb(0xfff6e1)),
            Key::Stop => (rgb(0x943f43), rgb(0xaf5657), rgb(0xffccc2)),
        };
        match state {
            State::Highlight => {
                let fill = if matches!(self, Self::Primary(_)) {
                    mix(base, Color::WHITE, 0.25)
                } else {
                    base
                };
                (fill, rgb(0xffefa6), legend)
            }
            State::Down => (
                mix(base, Color::BLACK, 0.04),
                mix(edge, Color::WHITE, 0.6),
                legend,
            ),
            _ => (base, edge, legend),
        }
    }
}

// Stretch each strip between its two end caps. Repeating the middle rows
// keeps the CRT lines at their native pitch even on a tall two-line key.
fn face(mesh: &mut Mesh, r: Rect, bright: bool, state: State, base: Color, edge: Color) {
    let inside = r.shrink(2.);
    let n = 3 * (((inside.height() - 4.) / 20.).ceil() as usize + 2) + 2;
    mesh.reserve_vertices(4 * n);
    mesh.reserve_triangles(2 * n);
    let white = uv(255.5, 0.5, 0., 0.);
    mesh.add_rect_with_uv(r, white, Color::BLACK);
    mesh.add_rect_with_uv(r.shrink(1.), white, edge);
    let sx = if bright { 104. } else { 0. };
    let sy = state as u8 as f32 * 24.;
    let mut strip = |y: f32, v: f32, h: f32| {
        for (x, u, width, span) in [
            (inside.left(), 0., 5., 5.),
            (inside.left() + 5., 5., inside.width() - 10., 94.),
            (inside.right() - 5., 99., 5., 5.),
        ] {
            mesh.add_rect_with_uv(
                Rect::from_min_size(pos2(x, y), vec2(width, h)),
                uv(sx + u, sy + v, span, h),
                base,
            );
        }
    };
    strip(inside.top(), 0., 2.);
    let mut top = inside.top() + 2.;
    let end = inside.bottom() - 2.;
    while top < end {
        strip(top, 2., (end - top).min(20.));
        top += 20.;
    }
    strip(end, 22., 2.);
}

fn legend(
    p: &Painter,
    width: f32,
    text: &str,
    mut font: FontId,
    color: Color,
) -> std::sync::Arc<egui::Galley> {
    let mut galley = p.layout_no_wrap(text.to_owned(), font.clone(), color);
    if galley.size().x > width {
        font.size *= width / galley.size().x;
        galley = p.layout_no_wrap(text.to_owned(), font, color);
    }
    galley
}

/// Batch the plates behind their labels. A complete toolbar uses one
/// textured mesh plus the font atlas, independent of the number of keys.
pub(super) struct Keys<'a> {
    ui: &'a Ui,
    mesh: Mesh,
}

pub(super) fn group<R>(ui: &Ui, draw: impl FnOnce(&mut Keys<'_>) -> R) -> R {
    let p = ui.painter();
    let before_text = p.add(egui::Shape::Noop);
    let mut keys = Keys {
        ui,
        mesh: Mesh::with_texture(controls(p)),
    };
    let result = draw(&mut keys);
    if !keys.mesh.is_empty() {
        p.set(before_text, keys.mesh);
    }
    result
}

fn interact(ui: &Ui, r: Rect, id: Action, caption: &str) -> Response {
    let response = ui
        .interact(r, ui.id().with(("key", id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), caption)
    });
    response
}

impl Keys<'_> {
    /// Join the original corner pieces at the centres of their luminous traces.
    pub(super) fn frame(&mut self, r: Rect, accent: Color) {
        if !self.ui.is_rect_visible(r) {
            return;
        }
        let m = &mut self.mesh;
        let scale = 0.5;
        let tint = mix(accent, Color::WHITE, 0.1);
        let line = mix(tint, Color::BLACK, 0.46);
        let x = r.left();
        let y = r.top();
        let right = r.right();
        let bottom = r.bottom();
        let white = uv(255.5, 0.5, 0., 0.);
        for (a, b) in [
            (pos2(x, y), pos2(right, y + 1.)),
            (pos2(x, bottom - 1.), pos2(right, bottom)),
            (pos2(x, y), pos2(x + 1., bottom)),
            (pos2(right - 1., y), pos2(right, bottom)),
        ] {
            m.add_rect_with_uv(Rect::from_min_max(a, b), white, line);
        }
        for (origin, sx, sy, cx, cy, w, h) in [
            (r.left_top(), 0., 96., 16., 19., 91., 59.),
            (r.right_top(), 95., 96., 66., 19., 86., 89.),
            (r.left_bottom(), 0., 155., 16., 48., 95., 66.),
            (r.right_bottom(), 95., 185., 141., 53., 161., 71.),
        ] {
            let dest = Rect::from_min_size(origin - vec2(cx, cy) * scale, vec2(w, h) * scale);
            // Sample within the outermost texel centres so minification cannot
            // borrow a bright pixel from the neighbouring corner.
            let src = uv(sx, sy, w, h).shrink(0.5 / 256.);
            m.add_rect_with_uv(dest, src, tint);
        }
    }

    fn paint_key(
        &mut self,
        response: &Response,
        caption: &str,
        hint: Option<&str>,
        key: Key,
        font: FontId,
        play: bool,
    ) {
        let p = self.ui.painter();
        let r = response.rect;
        if !p.clip_rect().intersects(r) || r.width() < 16. || r.height() < 10. {
            return;
        }
        let state = State::of(response);
        let (base, edge, color) = key.colours(state);
        let primary = matches!(key, Key::Primary(_)) && state != State::Disabled;
        face(
            &mut self.mesh,
            p.round_rect_to_pixels(r),
            primary,
            state,
            base,
            edge,
        );
        let mut center = r.center() + vec2(0., if state == State::Down { 1. } else { 0. });
        let width = r.width() - if r.width() < 64. { 10. } else { 15. };
        let text = legend(p, width, caption, font, color);
        if play && width > 210. && text.size().x + 44. <= width {
            let icon =
                Rect::from_center_size(center - vec2(text.size().x * 0.5 + 4., 0.), vec2(28., 28.));
            self.mesh.add_rect_with_uv(
                icon,
                uv(202., 100., 45., 46.),
                mix(base, Color::WHITE, 0.3),
            );
            center.x += 17.;
        }
        if let Some(detail) = hint {
            let hint = legend(p, width, detail, label(12.), color);
            p.galley(center + vec2(0., 11.) - hint.size() * 0.5, hint, color);
            center.y -= 8.;
        }
        p.galley(center - text.size() * 0.5, text, color);
    }

    pub(super) fn button(
        &mut self,
        r: Rect,
        id: Action,
        caption: &str,
        hint: Option<&str>,
        key: Key,
        compact: bool,
    ) -> Response {
        let response = interact(self.ui, r, id, caption);
        let font = if compact {
            small(14.)
        } else if r.height() >= 50. {
            condensed(24.)
        } else if r.width() < 136. {
            small(15.)
        } else {
            label(15.)
        };
        let play = matches!(key, Key::Primary(_)) && !compact && hint.is_none();
        self.paint_key(&response, &caption.to_uppercase(), hint, key, font, play);
        response
    }
}

// The masthead and the home picker share the full-size-only shell sheet.
pub(super) fn shell(p: &Painter) -> Mesh {
    Mesh::with_texture(art(
        p.ctx(),
        "Ruthless.com shell controls",
        include_bytes!("../../assets/ruthless/ui/Shell controls.png"),
    ))
}

fn shell_uv(x: f32, y: f32, w: f32, h: f32) -> Rect {
    let size = vec2(256., 170.);
    Rect::from_min_size((vec2(x, y) / size).to_pos2(), vec2(w, h) / size)
}

pub(super) fn emblem(mesh: &mut Mesh, r: Rect, corporation: Corporation) {
    let i = corporation as usize;
    let src = shell_uv((i % 4 * 64) as f32, (i / 4 * 64) as f32, 64., 64.);
    mesh.add_rect_with_uv(r, src, Color::WHITE);
}

pub(super) fn arrow(
    mesh: &mut Mesh,
    ui: &Ui,
    r: Rect,
    dest: Corporation,
    left: bool,
    accent: Color,
) -> Response {
    let response = interact(ui, r, Action::Select(dest), dest.name());
    let p = ui.painter();
    let state = State::of(&response);
    let i = state as usize;
    let mut src = shell_uv(
        152. + (i % 2 * 28) as f32,
        128. + (i / 2 * 21) as f32,
        28.,
        21.,
    );
    if left {
        std::mem::swap(&mut src.min.x, &mut src.max.x);
    }
    let dest = Rect::from_center_size(r.center(), vec2(r.width(), 25.));
    let tint = match state {
        State::Highlight => Color::WHITE,
        State::Down => accent,
        _ => mix(accent, Color::WHITE, 0.32),
    };
    mesh.add_rect_with_uv(p.round_rect_to_pixels(dest), src, tint);
    response
}

/// Wide, recessed menu slots from the shell, over the corporation banner.
pub(super) fn menu(
    mesh: &mut Mesh,
    ui: &Ui,
    r: Rect,
    id: Action,
    caption: &str,
    accent: Color,
) -> Response {
    let response = interact(ui, r, id, caption);
    let p = ui.painter();
    let state = State::of(&response);
    let rim = match state {
        State::Highlight => accent,
        State::Down => Color::from_gray(85),
        _ => Color::from_gray(192),
    };
    mesh.add_rect_with_uv(r, shell_uv(0., 128., 151., 35.), rim);
    let text = if state == State::Highlight {
        Color::WHITE
    } else {
        accent
    };
    let at = r.center() + vec2(0., if state == State::Down { 1. } else { 0. });
    let glyphs = legend(
        p,
        r.width() - 12.,
        &caption.to_uppercase(),
        condensed(19.),
        text,
    );
    p.galley(at - glyphs.size() * 0.5, glyphs, text);
    response
}

pub(crate) fn setting(caption: &str, size: Vec2, primary: Option<Color>) -> impl egui::Widget + '_ {
    move |ui: &mut Ui| {
        let font = if size.y > 26. { small(16.) } else { small(14.) };
        let width = if size.x > 0. {
            size.x
        } else {
            ui.painter()
                .layout_no_wrap(caption.to_owned(), font.clone(), Color::WHITE)
                .size()
                .x
                + 20.
        };
        let (_, response) = ui.allocate_exact_size(vec2(width, size.y), Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), caption)
        });
        group(ui, |keys| {
            keys.paint_key(
                &response,
                caption,
                None,
                primary.map_or(Key::Plain, Key::Primary),
                font,
                false,
            )
        });
        response
    }
}

pub(super) fn checkbox(ui: &mut Ui, checked: &mut bool, caption: &str, t: &super::Palette) {
    let text =
        ui.painter()
            .layout_no_wrap(caption.to_owned(), crate::theme::body_font(13.), t.text);
    let (r, mut response) = ui.allocate_exact_size(vec2(24. + text.size().x, 22.), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            response.enabled(),
            *checked,
            caption,
        )
    });
    let p = ui.painter();
    let src = uv(236., if *checked { 22. } else { 0. }, 18., 22.);
    let dest = Rect::from_min_size(r.min, vec2(18., 22.));
    p.image(controls(p), dest, src, t.primary);
    if response.hovered() || response.has_focus() {
        p.rect_stroke(dest.shrink2(vec2(0., 2.)), 0., (1., t.primary));
    }
    p.galley(
        r.left_center() + vec2(24., -text.size().y * 0.5),
        text,
        t.text,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_focus_lights_a_key_and_disabled_keys_ignore_activation() {
        let ctx = egui::Context::default();
        crate::theme::configure_fonts(&ctx);
        let frame = |enabled, events| {
            let mut observed = None;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response =
                        ui.add_enabled(enabled, setting("Preview", vec2(86., 24.), None));
                    observed = Some((State::of(&response), response.clicked()));
                });
            });
            let (state, clicked) = observed.unwrap();
            if state != State::Up {
                assert!(output
                    .textures_delta
                    .set
                    .iter()
                    .all(|(id, _)| *id == TextureId::default()));
            }
            (state, clicked)
        };
        let key = |key, pressed| egui::Event::Key {
            key,
            pressed,
            physical_key: None,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        use egui::Key::{Enter, Tab};
        assert_eq!(frame(true, vec![]), (State::Up, false));
        assert_eq!(frame(true, vec![key(Tab, true)]), (State::Highlight, false));
        assert_eq!(
            frame(true, vec![key(Tab, false), key(Enter, true)]),
            (State::Highlight, true)
        );
        assert_eq!(
            frame(false, vec![key(Enter, false)]),
            (State::Disabled, false)
        );
        assert_eq!(
            frame(false, vec![key(Enter, true)]),
            (State::Disabled, false)
        );
    }

    fn luminance(c: Color) -> f32 {
        let linear = egui::Rgba::from(c);
        0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
    }

    #[test]
    fn enabled_labels_contrast_with_even_the_least_favourable_scanline() {
        let sheet = eframe::icon_data::from_png_bytes(CONTROLS).unwrap();
        assert_eq!((sheet.width, sheet.height), (256, 256));
        let pixels = sheet.rgba.as_chunks::<4>().0;
        for state in [State::Up, State::Highlight, State::Down] {
            // Sample only the tiled field behind the label, excluding the
            // bevel and the two end caps. Both variants are opaque masks.
            let top = state as usize * 24;
            let mut darkest = u8::MAX;
            let mut lightest = u8::MIN;
            for y in top + 2..top + 22 {
                for x in 5..99 {
                    let mask = |i: usize| {
                        let [r, g, b, a] = pixels[y * 256 + i];
                        assert_eq!([g, b, a], [r, r, 255]);
                        r
                    };
                    darkest = darkest.min(mask(x + 104));
                    lightest = lightest.max(mask(x));
                }
            }
            for corp in Corporation::ALL {
                let t = crate::ruthless::palette(corp);
                for key in [
                    Key::Primary(t.primary),
                    Key::Primary(t.secondary),
                    Key::Plain,
                    Key::Stop,
                ] {
                    let bright = matches!(key, Key::Primary(_));
                    let worst = if bright { darkest } else { lightest };
                    let (base, _, text) = key.colours(state);
                    let bg = mix(Color::BLACK, base, f32::from(worst) / 255.);
                    let (light, dark) = if bright { (bg, text) } else { (text, bg) };
                    let ratio = (luminance(light) + 0.05) / (luminance(dark) + 0.05);
                    assert!(ratio >= 4.5, "{corp:?} {key:?} {state:?} contrast {ratio}");
                }
            }
        }
    }
}

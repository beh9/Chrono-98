//! Retain just the display values for the outgoing frame. The live
//! controller supplies the controls throughout, even when a sweep is interrupted.
use super::widgets::{digits, gradient, lamp, shadow_text};
use super::{
    cached_texture, city, condensed, load_png, mix, rgb, serif, small, with_alpha, ArtKey, Color,
    Skin,
};
use crate::model::{Corporation, InterruptedReturn, SessionPhase};
use crate::view::{Mode, View};
use crate::APP_NAME;
use egui::{pos2, vec2, Align2, Context, Id, Painter, Rect};
use std::time::Duration;

const SWEEP_SECONDS: f64 = 0.46;

pub(super) fn phase(v: View<'_>) -> (&'static str, Color) {
    let t = v.palette;
    match v.state.phase() {
        SessionPhase::Idle => ("Standby", t.primary),
        SessionPhase::Work => ("Working", t.primary),
        SessionPhase::Waiting => ("Break queued", t.wait),
        SessionPhase::BreakReady => ("Break ready", t.secondary),
        SessionPhase::Break => ("On break", t.secondary),
        SessionPhase::BreakDone => ("Break over", t.primary),
        SessionPhase::Interrupted => ("Interrupted", t.danger),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum News {
    Alarm,
    FeetUp,
    Return,
    Paperwork,
    Hold,
}

impl News {
    fn for_view(v: View<'_>) -> Option<Self> {
        if !v.config.ruthless.news_art {
            return None;
        }
        match v.state.phase() {
            SessionPhase::BreakReady => Some(Self::Alarm),
            SessionPhase::Break => Some(Self::FeetUp),
            SessionPhase::BreakDone => Some(Self::Return),
            SessionPhase::Interrupted => {
                let back = v
                    .state
                    .active_session
                    .as_ref()
                    .and_then(|s| s.interrupt_return.as_ref());
                Some(if matches!(back, Some(InterruptedReturn::Break(_))) {
                    Self::Hold
                } else {
                    Self::Paperwork
                })
            }
            _ => None,
        }
    }

    fn illustration(self) -> (&'static str, &'static [u8], f32, f32) {
        macro_rules! news {
            ($number:literal, $width:literal, $focus:literal) => {
                (
                    concat!("News illustration ", $number),
                    include_bytes!(concat!(
                        "../../assets/ruthless/news/ai-6x/illustration ",
                        $number,
                        ".png"
                    )),
                    $width,
                    $focus,
                )
            };
        }
        // Keep the crops in the original 229 × 182 coordinate space.
        match self {
            Self::Alarm => news!("39", 225., 96.),
            Self::FeetUp => news!("33", 210., 94.),
            Self::Return => news!("22", 220., 108.),
            Self::Paperwork => news!("27", 210., 74.),
            Self::Hold => news!("15", 210., 76.),
        }
    }

    fn paint(self, p: &Painter, rect: Rect) {
        let (name, bytes, width, focus) = self.illustration();
        // Share the active scene between window sizes. Let outgoing scenes
        // expire after the sweep, even while the full layout is kept warm.
        let image = cached_texture(p.ctx(), ArtKey::Effect(name), || {
            load_png(p.ctx(), name, bytes)
        });
        let height = (width / rect.aspect_ratio()).clamp(68., 182.);
        let center = focus.clamp(height * 0.5, 182. - height * 0.5);
        let uv =
            Rect::from_center_size(pos2(0.5, center / 182.), vec2(width / 229., height / 182.));
        let scale = (rect.width() / width).min(rect.height() / height);
        p.rect_filled(rect, 0., Color::BLACK);
        p.image(
            image.id(),
            Rect::from_center_size(rect.center(), vec2(width, height) * scale),
            uv,
            Color::WHITE,
        );
    }
}

#[derive(Clone)]
struct Readout {
    pass: u64,
    pinned: bool,
    phase: SessionPhase,
    status: (&'static str, Color),
    corp: Corporation,
    news: Option<News>,
    digits: String,
    progress: Option<f32>,
    work_ms: i64,
    growth: Option<city::Growth>,
}

#[derive(Clone)]
struct Animation {
    current: Readout,
    outgoing: Option<(Readout, f64)>,
}

impl Animation {
    fn update(&mut self, next: Readout, now: f64, motion: bool, upgrades_ms: [i64; 4]) -> f32 {
        let old = std::mem::replace(&mut self.current, next);
        let current = &mut self.current;
        // Don't replay changes missed while pinned or using the other theme.
        if !motion || old.pinned != current.pinned || old.pass + 1 != current.pass {
            self.outgoing = None;
            return 1.;
        }
        // An office can grow as a break is queued. Keep its animation local
        // and independent of any simultaneous change to the timer.
        let changed_scene = old.corp != current.corp || old.news != current.news;
        if !changed_scene
            && !current.pinned
            && current.news.is_none()
            && current.phase != SessionPhase::Idle
        {
            current.growth = city::Growth::start(old.work_ms, current.work_ms, upgrades_ms, now)
                .or_else(|| old.growth?.advance(now));
        }
        if old.phase != current.phase || changed_scene {
            self.outgoing = Some((old, now));
        }
        if let Some((previous, since)) = &mut self.outgoing {
            // Keep both halves of a sweep on the same construction frame.
            previous.growth = previous.growth.and_then(|effect| effect.advance(now));
            let t = ((now - *since) / SWEEP_SECONDS).clamp(0., 1.) as f32;
            if t < 1. {
                return t * t * (3. - 2. * t);
            }
            self.outgoing = None;
        }
        1.
    }
}

/// A rolling status plate and a CRT raster sweep shared by both window sizes.
pub(super) struct Display {
    animation: Animation,
    fraction: f32,
    resizing: bool,
}

impl Display {
    pub(super) fn pending_upgrade(&self) -> Option<&'static str> {
        self.animation
            .current
            .growth
            .and_then(city::Growth::pending_label)
    }

    pub(super) fn reset(ctx: &Context) {
        ctx.data_mut(|data| data.remove::<Animation>(Id::new("ruthless display")));
    }

    pub(super) fn new(ctx: &Context, v: View<'_>, work_ms: i64) -> Self {
        let settings = &v.config.ruthless;
        let readout = Readout {
            pass: ctx.cumulative_pass_nr(),
            pinned: matches!(v.mode, Mode::Pinned),
            phase: v.state.phase(),
            status: phase(v),
            corp: settings.corporation,
            news: News::for_view(v),
            digits: v.state.timer(v.now_ms),
            progress: v.state.progress(v.now_ms),
            work_ms,
            growth: None,
        };
        if matches!(v.mode, Mode::Transition { .. }) {
            // Window motion takes over the display and clears an active sweep.
            Self::reset(ctx);
            return Self {
                animation: Animation {
                    current: readout,
                    outgoing: None,
                },
                fraction: 1.,
                resizing: true,
            };
        }
        let now = ctx.input(|i| i.time);
        let id = Id::new("ruthless display");
        let (animation, fraction) = ctx.data_mut(|data| {
            let state = data.get_temp_mut_or_insert_with(id, || Animation {
                current: readout.clone(),
                outgoing: None,
            });
            let t = state.update(readout, now, settings.motion, settings.upgrade_ms());
            (state.clone(), t)
        });
        if animation.outgoing.is_some() {
            ctx.request_repaint();
        }
        Self {
            animation,
            fraction,
            resizing: false,
        }
    }

    fn sweep(&self, p: &Painter, r: Rect, draw: impl Fn(&Painter, &Readout)) {
        let p = p.with_clip_rect(r);
        let current = &self.animation.current;
        if let Some((previous, _)) = &self.animation.outgoing {
            let y = p.round_to_pixel(r.top() + self.fraction * r.height());
            let (top, bottom) = r.split_top_bottom_at_y(y);
            if bottom.is_positive() {
                draw(&p.with_clip_rect(bottom), previous);
            }
            if top.is_positive() {
                draw(&p.with_clip_rect(top), current);
            }
            beam(&p, r, y, current.status.1);
        } else {
            draw(&p, current);
        }
    }

    pub(super) fn title(&self, p: &Painter, r: Rect, text: Color) {
        let p = p.with_clip_rect(r.shrink(2.));
        let draw = |frame: &Readout, offset: f32| {
            let (name, light) = frame.status;
            let row = r.translate(vec2(0., offset * r.height()));
            lamp(&p, row.left_center() + vec2(18., 0.), light, true);
            shadow_text(
                &p,
                row.left_center() + vec2(33., 0.),
                Align2::LEFT_CENTER,
                name,
                condensed(26.),
                light,
            );
            // At high zoom the phase can take the whole width of the plate.
            if row.width() < 316. {
                return;
            }
            let caption = match frame.phase {
                SessionPhase::Waiting => "WAIT REMAINING",
                SessionPhase::Break => "BREAK REMAINING",
                SessionPhase::Interrupted => "TIME AWAY",
                SessionPhase::BreakReady | SessionPhase::BreakDone => "CONFIRM BELOW",
                _ => "SESSION TIME",
            };
            p.text(
                row.right_center() - vec2(34., 0.),
                Align2::RIGHT_CENTER,
                caption,
                small(13.),
                text,
            );
        };
        if let Some((old, _)) = &self.animation.outgoing {
            if old.phase != self.animation.current.phase {
                draw(old, -self.fraction);
                draw(&self.animation.current, 1. - self.fraction);
                return;
            }
        }
        draw(&self.animation.current, 0.);
    }

    fn split_screen(screen: Rect) -> (Rect, Rect) {
        let height = (screen.height() * 0.32).clamp(88., 150.);
        screen.split_top_bottom_at_y(screen.top() + height)
    }

    pub(super) fn full_digits(screen: Rect) -> Rect {
        let (lcd, _) = Self::split_screen(screen);
        lcd.shrink2(vec2(14., (lcd.height() * 0.16).min(16.)))
    }

    pub(super) fn pinned_digits(lcd: Rect) -> Rect {
        Rect::from_min_max(lcd.min + vec2(109., 8.), lcd.max - vec2(92., 9.))
    }

    pub(super) fn full(&self, p: &Painter, screen: Rect, v: View<'_>, time: f32) {
        let settings = &v.config.ruthless;
        let (lcd, scene) = Self::split_screen(screen);
        // A stacked layout can scroll the entire skyline out of view.
        if settings.motion
            && self.animation.current.news.is_none()
            && scene.intersects(p.clip_rect())
        {
            p.ctx()
                .request_repaint_after(Duration::from_millis(city::TICK_MS));
        }
        let digital = Self::full_digits(screen);
        // Preserve the skyline's proportions in short windows.
        let scene_height = scene.height().max(scene.width() / 3.9);
        let picture = Rect::from_center_size(scene.center(), vec2(scene.width(), scene_height));
        self.sweep(p, screen, |p, frame| {
            let (_, light) = frame.status;
            if let Some(news) = frame.news {
                news.paint(p, picture);
            } else {
                city::paint(
                    p,
                    picture,
                    Skin::get(frame.corp),
                    frame.work_ms,
                    time,
                    settings.upgrade_ms(),
                    frame.growth,
                );
            }
            gradient(
                p,
                lcd,
                mix(v.palette.surface_deep, light, 0.055),
                rgb(0x080910),
            );
            let fade = Rect::from_min_size(scene.min, vec2(scene.width(), 16.));
            gradient(p, fade, rgb(0x080910), with_alpha(rgb(0x080910), 0));
            if !self.resizing {
                digits(p, digital, &frame.digits, light);
            }
            if settings.scanlines {
                for i in 0..(screen.height() / 3.) as usize {
                    p.hline(
                        screen.x_range(),
                        screen.top() + i as f32 * 3.,
                        (0.65, Color::from_black_alpha(36)),
                    );
                }
            }
            if let Some(fraction) = frame.progress {
                let track = Rect::from_min_size(
                    screen.left_bottom() - vec2(0., 7.),
                    vec2(screen.width(), 7.),
                );
                p.rect_filled(track, 0., Color::BLACK);
                p.rect_filled(
                    Rect::from_min_size(track.min, vec2(track.width() * fraction, track.height())),
                    0.,
                    light,
                );
            }
        });
    }

    fn pinned_banner(&self, p: &Painter, banner: Rect) {
        // The toolbar always shows the current thumbnail, even during a timer sweep.
        let p = &p.with_clip_rect(banner);
        let frame = &self.animation.current;
        let skin = Skin::get(frame.corp);
        skin.banner(p, banner, 155);
        if let Some(news) = frame.news {
            let thumbnail = Rect::from_min_max(banner.right_top() - vec2(72., 0.), banner.max);
            news.paint(p, thumbnail);
            p.vline(thumbnail.left(), thumbnail.y_range(), (1., skin.accent));
        }
        shadow_text(
            p,
            banner.center() - vec2(28., 0.),
            Align2::CENTER_CENTER,
            &format!("{APP_NAME}    /    {}", frame.corp.name()),
            serif(14.),
            rgb(0xfff6e4),
        );
    }

    pub(super) fn pinned(&self, p: &Painter, lcd: Rect, banner: Rect) {
        self.pinned_banner(p, banner);
        let digital = Self::pinned_digits(lcd);
        // End the sweep before Expand. A stripe behind the key would reappear
        // on its far side, and the progress track belongs to the live timer.
        let body = Rect::from_min_max(
            lcd.min + vec2(2., 2.),
            pos2(digital.right(), lcd.bottom() - 4.),
        );
        self.sweep(p, body, |p, frame| {
            let (name, light) = frame.status;
            lamp(p, lcd.left_center() + vec2(13., 0.), light, true);
            p.text(
                lcd.left_center() + vec2(25., 0.),
                Align2::LEFT_CENTER,
                name.to_uppercase(),
                small(13.),
                light,
            );
            if !self.resizing {
                digits(p, digital, &frame.digits, light);
            }
        });
        let current = &self.animation.current;
        if let Some(frac) = current.progress {
            p.hline(
                lcd.left() + 3.0..=lcd.left() + 3. + (lcd.width() - 6.) * frac,
                lcd.bottom() - 3.,
                (2., current.status.1),
            );
        }
    }
}

fn beam(p: &Painter, r: Rect, y: f32, light: Color) {
    let trail = (r.height() * 0.14).clamp(5., 24.);
    let glow = Rect::from_min_max(pos2(r.left(), y - trail), pos2(r.right(), y));
    gradient(p, glow, with_alpha(light, 0), with_alpha(light, 94));
    p.hline(r.x_range(), y, (1., mix(light, Color::WHITE, 0.45)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{Action, Controller};
    use crate::model::{BreakKind, ThemeFamily};

    #[test]
    fn ai_scenes_preserve_the_source_frames_and_transparency() {
        use eframe::icon_data::from_png_bytes;
        use News::*;

        // The originals are reference data for this test only.
        macro_rules! source {
            ($n:literal) => {
                include_bytes!(concat!(
                    "../../assets/ruthless/news/illustration ",
                    $n,
                    ".png"
                ))
                .as_slice()
            };
        }
        for (scene, reference) in [
            (Alarm, source!("39")),
            (FeetUp, source!("33")),
            (Return, source!("22")),
            (Paperwork, source!("27")),
            (Hold, source!("15")),
        ] {
            let original = from_png_bytes(reference).unwrap();
            let image = from_png_bytes(scene.illustration().1).unwrap();
            assert_eq!((original.width, original.height), (229, 182));
            assert_eq!((image.width, image.height), (229 * 6, 182 * 6));
            for (i, &alpha) in image.rgba.iter().skip(3).step_by(4).enumerate() {
                let x = (i % image.width as usize) / 6;
                let y = (i / image.width as usize) / 6;
                assert_eq!(alpha, original.rgba[4 * (y * 229 + x) + 3], "{scene:?}");
            }
        }
    }

    fn sample(ctx: &Context, state: &Controller, now: f64, work_ms: i64) -> Display {
        let raw = egui::RawInput {
            time: Some(now),
            ..Default::default()
        };
        let mut result = None;
        let _ = ctx.run(raw, |ctx| {
            let v = View {
                state,
                config: &state.config,
                palette: &crate::theme::Palette::for_config(&state.config),
                mode: Mode::Full,
                now_ms: (now * 1000.) as i64,
                copied: false,
            };
            result = Some(Display::new(ctx, v, work_ms));
        });
        result.unwrap()
    }

    #[test]
    fn ordinary_ticks_stay_still_and_a_new_phase_can_interrupt_a_sweep() {
        use Action::*;
        let ctx = Context::default();
        let mut state = Controller::default();
        state.config.family = ThemeFamily::Ruthless;
        state.config.short_wait_min = 0.;
        state.dispatch(Start, 0);
        assert_eq!(sample(&ctx, &state, 0., 0).fraction, 1.);
        assert_eq!(sample(&ctx, &state, 1., 1000).fraction, 1.);
        state.dispatch(Request(BreakKind::Short), 2000);
        let start = sample(&ctx, &state, 2., 2000);
        assert_eq!(start.fraction, 0.);
        assert_eq!(start.animation.current.news, Some(News::Alarm));
        let middle = sample(&ctx, &state, 2. + SWEEP_SECONDS / 2., 2000);
        assert!((middle.fraction - 0.5).abs() < 0.001);
        state.dispatch(Acknowledge, 2240);
        let next = sample(&ctx, &state, 2.24, 2000);
        assert_eq!(next.fraction, 0.);
        assert_eq!(next.animation.current.news, Some(News::FeetUp));
        assert_eq!(next.animation.outgoing.unwrap().0.news, Some(News::Alarm));
        state.dispatch(Interrupt, 2440);
        assert_eq!(
            sample(&ctx, &state, 2.44, 2000).animation.current.news,
            Some(News::Hold)
        );
        let done = sample(&ctx, &state, 3., 2000);
        assert!(done.animation.outgoing.is_none());
        assert_eq!(done.fraction, 1.);
        state.config.ruthless.motion = false;
        state.config.ruthless.news_art = false;
        let immediate = sample(&ctx, &state, 3.1, 2000);
        assert!(immediate.animation.current.news.is_none());
        assert!(immediate.animation.outgoing.is_none());
    }

    #[test]
    fn a_custom_upgrade_animates_only_the_office_and_resize_clears_it() {
        let ctx = Context::default();
        let mut state = Controller::default();
        state.config.family = ThemeFamily::Ruthless;
        state.config.ruthless.upgrade_minutes = [2., 4., 6., 8.];
        state.dispatch(Action::Start, 0);
        let growth = |now, work_ms| {
            let frame = sample(&ctx, &state, now, work_ms);
            assert_eq!(frame.fraction, 1.);
            frame.animation.current.growth.is_some()
        };
        assert!(!growth(119.9, 119_900));
        assert!(growth(120., 120_000));
        assert!(growth(120.1, 120_100));
        Display::reset(&ctx);
        assert!(!growth(120.2, 120_200));
    }

    #[test]
    fn queuing_a_break_at_an_upgrade_keeps_both_animations() {
        let ctx = Context::default();
        let mut state = Controller::default();
        state.config.family = ThemeFamily::Ruthless;
        state.dispatch(Action::Start, 0);
        sample(&ctx, &state, 299.9, 299_900);
        state.dispatch(Action::Request(BreakKind::Long), 300_000);
        let frame = sample(&ctx, &state, 300., 300_000);
        assert_eq!(frame.fraction, 0.);
        assert!(frame.animation.current.growth.is_some());
        let frame = sample(&ctx, &state, 301., 301_000);
        assert_eq!(frame.fraction, 1.);
        assert!(frame.animation.current.growth.is_some());

        // Cancel the wait so the beam crosses the office at the swap.
        // Both sides should show the same building.
        state.dispatch(Action::CancelWait, 301_430);
        sample(&ctx, &state, 301.43, 301_430);
        for (ms, pending) in [(301_749, true), (301_750, false)] {
            let frame = sample(&ctx, &state, ms as f64 / 1_000., ms);
            assert!(frame.fraction > 0. && frame.fraction < 1.);
            let (previous, _) = frame.animation.outgoing.unwrap();
            for side in [previous, frame.animation.current] {
                assert_eq!(side.growth.unwrap().pending_label().is_some(), pending);
            }
        }
    }
}

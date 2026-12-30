//! Drive real egui press/release passes without a window, filesystem or audio device.
//! These tests catch hit-target, widget-ID and theme routing bugs the model cannot.
use crate::controller::{Action, Controller, Effect};
use crate::model::{
    BreakKind, ClickSet, Corporation, Cue, CyberSound, GameSound, SessionPhase, SoundChoice,
    ThemeFamily, TickSound,
};
use crate::settings::{self, Command, Editor};
use crate::theme::{apply_visuals, configure_fonts, lerp_color, Palette};
use crate::view::{Mode, View};
use egui::{pos2, Context, Event, PointerButton, RawInput, Rect};
use std::time::Duration;

struct Harness {
    ctx: Context,
    state: Controller,
    editor: Option<Editor>,
    mode: Mode,
    full_size: egui::Vec2,
    now: i64,
    labels: Vec<(String, egui::Pos2)>,
    sweeps: Vec<Rect>,
    clock_segments: usize,
    cyber_clock: Option<Rect>,
    title_card: Option<(egui::TextureId, Rect)>,
    repaint_after: Duration,
}

impl Harness {
    fn new(family: ThemeFamily) -> Self {
        let ctx = Context::default();
        ctx.options_mut(|options| options.warn_on_id_clash = true);
        configure_fonts(&ctx);
        let mut state = Controller::default();
        state.config.family = family;
        state.config.ruthless.motion = false;
        Self {
            ctx,
            state,
            editor: None,
            mode: Mode::Full,
            full_size: crate::app::FULL_WINDOW_SIZE,
            now: 0,
            labels: Vec::new(),
            sweeps: Vec::new(),
            clock_segments: 0,
            cyber_clock: None,
            title_card: None,
            repaint_after: Duration::MAX,
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> (Option<Action>, Option<Command>) {
        let size = match self.mode {
            Mode::Pinned => crate::app::COMPACT_HUD_SIZE,
            Mode::Full => self.full_size,
            Mode::Transition {
                progress,
                to_compact,
                expanded_size,
                compact_size,
            } => {
                let t = if to_compact { progress } else { 1. - progress };
                egui::lerp(expanded_size..=compact_size, t)
            }
        };
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(self.now as f64 / 1000.),
            events,
            ..Default::default()
        };
        let family = self
            .editor
            .as_ref()
            .map_or(&self.state.config, |e| &e.draft)
            .family;
        let timer = (family == ThemeFamily::Cyberpunk).then(|| self.state.timer(self.now));
        let mut action = None;
        let mut command = None;
        let output = self.ctx.run(raw, |ctx| {
            let config = self
                .editor
                .as_ref()
                .map_or(&self.state.config, |editor| &editor.draft);
            let palette = Palette::for_config(config);
            apply_visuals(ctx, &palette);
            let view = View {
                state: &self.state,
                config,
                palette: &palette,
                mode: self.mode,
                now_ms: self.now,
                copied: false,
            };
            action = view.show(ctx);
            if let Some(editor) = self.editor.as_mut() {
                command = settings::show(ctx, editor, &palette);
            }
        });
        self.repaint_after = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        // Only the bright leading edge of a sweep counts, excluding the CRT
        // scanlines, bevels and countdown progress bar.
        let p = Palette::for_config(&self.state.config);
        let beams = [p.primary, p.secondary, p.wait, p.danger].map(|light| {
            egui::epaint::ColorMode::Solid(lerp_color(light, egui::Color32::WHITE, 0.45))
        });
        self.labels.clear();
        self.sweeps.clear();
        self.clock_segments = 0;
        self.cyber_clock = None;
        self.title_card = None;
        let manager = self.ctx.tex_manager();
        let textures = manager.read();
        for clipped in output.shapes {
            match clipped.shape {
                egui::Shape::Mesh(mesh)
                    if textures
                        .meta(mesh.texture_id)
                        .is_some_and(|t| t.name == "Ruthless.com title card") =>
                {
                    assert!(self
                        .title_card
                        .replace((mesh.texture_id, mesh.calc_bounds()))
                        .is_none());
                }
                egui::Shape::Text(label) => {
                    // egui reports ambiguous hit targets in a debug overlay.
                    let text = label.galley.text();
                    assert!(!text.contains("use of widget ID"), "{text}");
                    // The telemetry cards can contain the same time in 16pt.
                    if timer.as_deref() == Some(text)
                        && label.galley.job.sections[0].format.font_id.size > 20.
                    {
                        let rect = Rect::from_min_size(label.pos, label.galley.size());
                        assert!(self.cyber_clock.replace(rect).is_none(), "two live clocks");
                    }
                    self.labels
                        .push((text.into(), label.pos + label.galley.size() * 0.5));
                }
                egui::Shape::LineSegment {
                    points: [a, b],
                    stroke,
                } if a.y == b.y && stroke.width == 1. && beams.contains(&stroke.color) => {
                    self.sweeps
                        .push(Rect::from_two_pos(a, b).intersect(clipped.clip_rect));
                }
                // Each Ruthless.com digit has seven hexagonal segments, lit or dark.
                egui::Shape::Path(path) if path.closed && path.points.len() == 6 => {
                    self.clock_segments += 1;
                }
                _ => {}
            }
        }
        (action, command)
    }

    fn resize_frame(&mut self, to_compact: bool, progress: f32) {
        self.mode = Mode::Transition {
            progress,
            to_compact,
            expanded_size: self.full_size,
            compact_size: crate::app::COMPACT_HUD_SIZE,
        };
        assert_eq!(self.frame(vec![]), (None, None));
    }

    fn scaffold_sheet(&self) -> Option<(egui::TextureId, [usize; 2])> {
        let textures = self.ctx.tex_manager();
        let textures = textures.read();
        let mut sheets = textures
            .allocated()
            .filter(|(_, meta)| meta.name.starts_with("Scaffold "));
        let (id, meta) = sheets.next()?;
        assert!(sheets.next().is_none(), "only keep the active sheet");
        Some((*id, meta.size))
    }

    fn click_setting(&mut self, text: &str, index: usize) -> Option<Command> {
        let &(_, pos) = self
            .labels
            .iter()
            .filter(|(s, _)| s == text)
            .nth(index)
            .unwrap_or_else(|| panic!("Missing setting {text} #{index}"));
        self.click(pos.x, pos.y).1
    }

    fn open_menu(&mut self, current: &str) {
        assert_eq!(self.click_setting(current, 0), Some(Command::Click));
        // The popup needs its first layout before egui positions it.
        self.frame(vec![]);
        self.frame(vec![]);
        assert!(self.ctx.memory(|m| m.any_popup_open()));
    }

    fn scroll_down(&mut self, pos: egui::Pos2, points: f32) {
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., -points),
            modifiers: Default::default(),
        }]);
        for _ in 0..24 {
            self.now += 30;
            self.frame(vec![]);
        }
    }

    fn click(&mut self, x: f32, y: f32) -> (Option<Action>, Option<Command>) {
        let pos = pos2(x, y);
        let ev = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)])
    }

    fn trigger(&mut self, x: f32, y: f32, expected: Action) {
        assert_eq!(
            self.click(x, y),
            (Some(expected), None),
            "click at {x}, {y}"
        );
        self.state.dispatch(expected, self.now);
    }
}

#[test]
fn steady_cyberpunk_countdowns_leave_the_fast_animation_loop() {
    for mode in [Mode::Full, Mode::Pinned] {
        for demo in ["waiting", "break"] {
            let mut h = Harness::new(ThemeFamily::default());
            h.mode = mode;
            crate::demo::setup(&mut h.state, demo, 0);
            assert_eq!(h.state.config.family, ThemeFamily::Cyberpunk);
            for i in 0..60 {
                h.now = i * 17;
                h.frame(vec![]);
                if i == 5 {
                    assert!(h.repaint_after < Duration::from_millis(32));
                }
            }
            for _ in 0..10 {
                h.now += 200;
                h.frame(vec![]);
                assert!(h.repaint_after >= Duration::from_millis(150), "{demo}");
            }
            h.state.dispatch(Action::Interrupt, h.now);
            h.now += 2_000;
            h.frame(vec![]);
            assert!(h.repaint_after < Duration::from_millis(32));
            h.state.dispatch(Action::Return, h.now);
            h.frame(vec![]);
            assert!(h.repaint_after < Duration::from_millis(32));
        }
    }
}

#[test]
fn short_cyberpunk_countdowns_keep_moving_and_alerts_keep_pulsing() {
    for mode in [Mode::Full, Mode::Pinned] {
        let mut h = Harness::new(ThemeFamily::Cyberpunk);
        h.mode = mode;
        h.state.config.short_wait_min = 0.1;
        h.state.dispatch(Action::Start, 0);
        h.state.dispatch(Action::Request(BreakKind::Short), 0);
        for i in 0..80 {
            h.now = i * 17;
            h.frame(vec![]);
        }
        assert!(h.repaint_after < Duration::from_millis(32));
        assert_eq!(h.state.tick(6_000), Effect::Alert(Cue::Start));
        for i in 0..80 {
            h.now = 6_000 + i * 17;
            h.frame(vec![]);
        }
        assert!(h.repaint_after < Duration::from_millis(32));
        assert_eq!(h.state.controls(), &[Action::Acknowledge]);
    }
}

#[test]
fn scrolled_out_skyline_does_not_animate_the_report() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.motion = true;
    h.full_size = egui::vec2(654., 360.);
    h.state.dispatch(Action::Start, 0);
    for _ in 0..5 {
        h.now += 100;
        h.frame(vec![]);
    }
    assert!(h.repaint_after <= Duration::from_millis(100));
    h.scroll_down(pos2(240., 180.), 1_200.);
    h.frame(vec![Event::PointerGone]);
    for _ in 0..10 {
        h.now += 100;
        h.frame(vec![]);
    }
    h.now = 5 * 60_000;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_none());
    assert!(h.repaint_after > Duration::from_secs(1));
}

#[test]
fn ruthless_shares_the_active_news_image_and_releases_old_scenes_while_pinned() {
    let mut h = Harness::new(ThemeFamily::default());
    crate::demo::setup(&mut h.state, "ruthless-break", 0);
    assert_eq!(h.state.config.ruthless.corporation, Corporation::Techno);
    let scene = |ctx: &Context| {
        let manager = ctx.tex_manager();
        let textures = manager.read();
        let mut news = textures
            .allocated()
            .filter(|(_, t)| t.name.starts_with("News illustration "));
        let (id, image) = news.next().unwrap();
        assert_eq!(image.size, [1374, 1092]);
        assert!(news.next().is_none());
        *id
    };
    h.frame(vec![]);
    let on_break = scene(&h.ctx);
    h.mode = Mode::Pinned;
    h.frame(vec![]);
    assert_eq!(scene(&h.ctx), on_break);
    h.state.dispatch(Action::Interrupt, h.now);
    h.frame(vec![]);
    h.frame(vec![]);
    let interrupted = scene(&h.ctx);
    assert_ne!(interrupted, on_break);
    h.mode = Mode::Full;
    h.frame(vec![]);
    assert_eq!(scene(&h.ctx), interrupted);
}

#[test]
fn ruthless_keys_share_a_static_sheet_and_let_the_pinned_view_sleep() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.mode = Mode::Pinned;
    h.state.config.ruthless.motion = true;
    h.state.dispatch(Action::Start, 0);
    let sheet = |ctx: &Context| {
        let manager = ctx.tex_manager();
        let textures = manager.read();
        let mut controls = textures
            .allocated()
            .filter(|(_, t)| t.name == "Ruthless.com controls");
        let (id, t) = controls.next().unwrap();
        assert_eq!(t.size, [256, 256]);
        assert!(controls.next().is_none());
        *id
    };
    h.frame(vec![]);
    let id = sheet(&h.ctx);
    let pos = pos2(45., 113.);
    h.frame(vec![Event::PointerMoved(pos)]);
    let press = |pressed, pos| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    assert_eq!(h.frame(vec![press(true, pos)]), (None, None));
    assert_eq!(sheet(&h.ctx), id);
    let outside = pos2(4., 4.);
    assert_eq!(
        h.frame(vec![Event::PointerMoved(outside), press(false, outside)]),
        (None, None)
    );
    for _ in 0..5 {
        h.now += 100;
        h.frame(vec![]);
    }
    assert!(h.repaint_after > Duration::from_secs(1));
    assert_eq!(sheet(&h.ctx), id);
    h.mode = Mode::Full;
    h.state.config.ruthless.corporation = Corporation::Fire;
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    assert_eq!(sheet(&h.ctx), id);
}

#[test]
fn ruthless_upgrades_reuse_the_city_tick_and_the_active_sheet() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.motion = true;
    crate::demo::setup(&mut h.state, "ruthless-techno:upgrade", 0);
    for t in [0, 100, 200, 2_900] {
        h.now = t;
        h.frame(vec![]);
    }
    assert!(h.scaffold_sheet().is_none());
    let city_tick = h.repaint_after;
    assert!(city_tick > Duration::from_millis(50));
    for (start, frames, size) in [
        (3_000, 10, [310, 184]),
        (4_000, 15, [310, 276]),
        (5_500, 10, [310, 184]),
    ] {
        let mut texture = None;
        for frame in 0..frames {
            h.now = start + frame * 100;
            h.frame(vec![]);
            assert!(h.sweeps.is_empty());
            assert_eq!(h.repaint_after, city_tick);
            let (id, dimensions) = h.scaffold_sheet().unwrap();
            assert_eq!(dimensions, size);
            assert_eq!(*texture.get_or_insert(id), id);
        }
    }
    h.now = 6_500;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_none());
    assert_eq!(h.repaint_after, city_tick);
}

#[test]
fn the_upgrade_message_changes_with_the_building_at_midpoint() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.motion = true;
    h.state.dispatch(Action::Start, 0);
    for (minute, pending, complete) in [
        (5, "Upgrading left office", "Office upgrade in 04:59"),
        (20, "Upgrading right office", "All offices upgraded"),
    ] {
        h.now = minute * 60_000 - 100;
        h.frame(vec![]);
        for (age, label) in [(0, pending), (1_749, pending), (1_750, complete)] {
            h.now = minute * 60_000 + age;
            h.frame(vec![]);
            assert!(
                h.labels.iter().any(|(s, _)| s == label),
                "{minute} min + {age} ms"
            );
        }
    }
}

#[test]
fn the_scaffold_skips_hidden_upgrades_and_stops_on_pin() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.upgrade_minutes = [1., 2., 3., 4.];
    h.state.dispatch(Action::Start, 0);
    h.frame(vec![]);
    // The first upgrade happens with motion disabled.
    h.now = 60_000;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_none());
    h.state.config.ruthless.motion = true;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_none());

    h.state.config.family = ThemeFamily::Cyberpunk;
    h.now = 120_000;
    h.frame(vec![]);
    h.state.config.family = ThemeFamily::Ruthless;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_none());

    // Waiting for a break still counts as work.
    h.state.dispatch(Action::Request(BreakKind::Long), h.now);
    h.frame(vec![]);
    h.now = 179_900;
    h.frame(vec![]);
    h.now = 180_000;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_some());
    h.mode = Mode::Pinned;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_none());
    h.now = 240_000;
    h.frame(vec![]);
    h.mode = Mode::Full;
    h.frame(vec![]);
    assert!(h.scaffold_sheet().is_none());
}

#[test]
fn ruthless_reuses_live_artwork_and_releases_it_after_a_sweep_or_theme_change() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.corporation = Corporation::ALL[0];
    h.state.config.ruthless.motion = true;
    h.state.dispatch(Action::Start, 0);
    let manager = h.ctx.tex_manager();
    let skylines = || {
        manager
            .read()
            .allocated()
            .filter(|(_, meta)| meta.name.ends_with(" skyline"))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>()
    };
    h.frame(vec![]);
    let (logo, bounds) = h.title_card.unwrap();
    let size = manager.read().meta(logo).unwrap().size;
    assert_eq!(size, [731, 196]);
    assert!((bounds.aspect_ratio() - 731. / 196.).abs() < 0.01);
    assert!(bounds.width() * 2. <= size[0] as f32);
    let original = skylines();
    assert_eq!(original.len(), 1);
    h.resize_frame(true, 0.5);
    h.mode = Mode::Pinned;
    h.frame(vec![]);
    assert!(h.title_card.is_none());
    h.resize_frame(false, 0.5);
    h.mode = Mode::Full;
    h.frame(vec![]);
    assert_eq!(skylines(), original);
    for corporation in Corporation::ALL.into_iter().skip(1) {
        h.state.dispatch(Action::Select(corporation), h.now);
        h.frame(vec![]);
        assert_eq!(h.title_card, Some((logo, bounds)));
        h.now += 200;
        h.frame(vec![]);
        assert_eq!(skylines().len(), 2);
        h.now += 300;
        h.frame(vec![]);
        assert_eq!(skylines().len(), 1);
    }
    h.state.config.family = ThemeFamily::Cyberpunk;
    h.frame(vec![]);
    assert_eq!(manager.read().num_allocated(), 1, "only the font atlas");
}

#[test]
fn both_themes_show_the_package_name_in_full_and_pinned_windows() {
    let name = env!("CARGO_PKG_NAME").to_ascii_uppercase();
    for family in ThemeFamily::ALL {
        let mut h = Harness::new(family);
        for mode in [Mode::Full, Mode::Pinned] {
            h.mode = mode;
            h.frame(vec![]);
            assert!(h.labels.iter().any(|(text, _)| text.starts_with(&name)));
        }
    }
}

#[test]
fn ruthless_home_work_break_and_report_buttons_drive_the_same_controller() {
    use Action::*;
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.trigger(939., 226., Select(Corporation::Techno));
    h.trigger(700., 70., Select(Corporation::Fire));
    h.trigger(272., 580., Start);
    h.now = 10_000;
    h.trigger(120., 558., Request(BreakKind::Short));
    h.trigger(424., 556., CancelWait);
    h.trigger(424., 556., Request(BreakKind::Long));
    h.trigger(160., 556., SkipWait);
    h.trigger(160., 615., Interrupt);
    h.trigger(160., 577., Return);
    assert_eq!(h.state.phase(), SessionPhase::Break);
    h.trigger(170., 557., EndBreak);
    h.trigger(435., 614., Stop);
    h.trigger(940., 148., CopyReport);
    h.trigger(700., 70., Select(Corporation::Organic));
    h.trigger(446., 70., Select(Corporation::Fire));
    h.trigger(175., 582., Resume);
    assert_eq!(h.state.phase(), SessionPhase::Work);
    h.trigger(900., 68., TogglePin);
}

#[test]
fn matching_break_durations_keep_distinct_buttons_and_hud_acknowledgements() {
    use Action::*;
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.long_break_min = h.state.config.short_break_min;
    h.state.config.long_wait_min = 0.;
    h.state.dispatch(Start, 0);
    h.trigger(128., 554., Request(BreakKind::Short));
    assert_eq!(h.state.phase(), SessionPhase::Waiting);
    h.mode = Mode::Pinned;
    h.trigger(144., 112., CancelWait);
    h.trigger(151., 112., Request(BreakKind::Long));
    assert_eq!(h.state.phase(), SessionPhase::BreakReady);
    h.trigger(165., 110., Acknowledge);
    h.now = 300_000;
    assert_eq!(h.state.tick(h.now), Effect::Alert(Cue::End));
    h.trigger(165., 110., Acknowledge);
    assert_eq!(h.state.phase(), SessionPhase::Work);
    h.trigger(366., 61., TogglePin);
}

#[test]
fn cyberpunk_config_previews_another_family_without_mutating_saved_choices() {
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    h.state.config.ruthless.corporation = Corporation::Clockwork;
    h.trigger(1014., 24., Action::Settings);
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.click_setting("RUTHLESS.COM", 0), Some(Command::Click));
    let draft = &h.editor.as_ref().unwrap().draft;
    assert_eq!(draft.family, ThemeFamily::Ruthless);
    assert_eq!(draft.ruthless.corporation, Corporation::Techno);
    h.frame(vec![]);
    assert!(h.labels.iter().any(|(s, _)| s == "RUTHLESS.COM AUDIO"));
    assert!(h.labels.iter().any(|(s, _)| s == "Ruthless.com"));
    h.click(756., 140.);
    assert_eq!(
        h.editor.as_ref().unwrap().draft.ruthless.corporation,
        Corporation::Organic
    );
    // Clicking the already-active tab must not discard a manual choice.
    h.click_setting("RUTHLESS.COM", 0);
    assert_eq!(
        h.editor.as_ref().unwrap().draft.ruthless.corporation,
        Corporation::Organic
    );
    assert_eq!(h.state.config.family, ThemeFamily::Cyberpunk);
    assert_eq!(h.state.config.ruthless.corporation, Corporation::Clockwork);
    assert_eq!(h.click(764., 620.).1, Some(Command::Save));
}

#[test]
fn narrow_theme_menu_selects_techno_without_resetting_other_preferences() {
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    h.full_size = egui::vec2(320., 690.);
    h.state.config.ruthless.corporation = Corporation::Fire;
    h.state.config.ruthless.volume = 0.37;
    h.state.config.ruthless.sound_end = SoundChoice::Muted;
    let saved = h.state.config.clone();
    h.editor = Some(Editor::new(&saved));
    h.frame(vec![]);
    h.frame(vec![]);
    h.click_setting(ThemeFamily::Cyberpunk.name(), 0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(
        h.click_setting(ThemeFamily::Ruthless.name(), 0),
        Some(Command::Click)
    );
    let mut expected = saved.clone();
    expected.family = ThemeFamily::Ruthless;
    expected.ruthless.corporation = Corporation::Techno;
    assert_eq!(h.editor.as_ref().unwrap().draft, expected);
    h.frame(vec![]);
    assert_eq!(h.click_setting("Cancel", 0), Some(Command::Cancel));
    assert_eq!(h.state.config, saved);
}

#[test]
fn cyberpunk_settings_opt_in_to_new_alerts_without_resetting_anything_else() {
    use crate::model::ThemePreset;
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    let c = &mut h.state.config;
    c.theme = ThemePreset::NeonSamurai;
    c.short_break_min = 11.;
    c.sound_start = SoundChoice::Game(GameSound::Title);
    c.cyberpunk_clicks = ClickSet::Ruthless;
    c.sound_end = SoundChoice::Muted;
    c.volume = 0.32;
    let saved = c.clone();
    h.editor = Some(Editor::new(&saved));
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(
        h.click_setting("Use Cyberpunk alerts", 0),
        Some(Command::Click)
    );
    let mut expected = saved.clone();
    expected.sound_start = SoundChoice::CYBER_START;
    expected.sound_end = SoundChoice::CYBER_END;
    assert_eq!(h.editor.as_ref().unwrap().draft, expected);
    h.frame(vec![]);
    h.open_menu(&expected.sound_start.display_label(&[]));
    let alternative = CyberSound::QuestComplete;
    assert_eq!(
        h.click_setting(alternative.label(), 0),
        Some(Command::Click)
    );
    expected.sound_start = SoundChoice::Cyber(alternative);
    assert_eq!(h.editor.as_ref().unwrap().draft, expected);
    h.frame(vec![]);
    assert_eq!(
        h.click_setting("Preview", 0),
        cfg!(feature = "audio").then_some(Command::Preview(Cue::Start))
    );
    assert_eq!(h.click_setting("Cancel", 0), Some(Command::Cancel));
    assert_eq!(h.state.config, saved);
}

#[test]
fn click_sets_are_independent_and_previewed_from_the_draft() {
    for (family, other) in [
        (ThemeFamily::Cyberpunk, ClickSet::Ruthless),
        (ThemeFamily::Ruthless, ClickSet::Cyberpunk),
    ] {
        let mut h = Harness::new(family);
        let saved = h.state.config.clone();
        let mut expected = saved.clone();
        h.editor = Some(Editor::new(&saved));
        h.frame(vec![]);
        h.frame(vec![]);
        for set in [other, ClickSet::Muted, saved.click_set()] {
            h.open_menu(expected.click_set().label());
            assert_eq!(h.click_setting(set.label(), 0), Some(Command::Click));
            match family {
                ThemeFamily::Cyberpunk => expected.cyberpunk_clicks = set,
                ThemeFamily::Ruthless => expected.ruthless.clicks = set,
            }
            assert_eq!(h.editor.as_ref().unwrap().draft, expected);
            h.frame(vec![]);
            assert_eq!(
                h.click_setting("Preview", 2),
                (cfg!(feature = "audio") && set != ClickSet::Muted)
                    .then_some(Command::PreviewClicks)
            );
            assert_eq!(h.state.config, saved);
        }
    }
}

#[test]
fn seconds_ticks_in_both_themes_preview_a_draft_at_its_own_level() {
    for family in ThemeFamily::ALL {
        let mut h = Harness::new(family);
        let saved = h.state.config.clone();
        h.editor = Some(Editor::new(&saved));
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(h.click_setting("Preview", 3), None);
        let mut current = TickSound::Off;
        for choice in TickSound::CYBERPUNK.into_iter().chain(TickSound::RUTHLESS) {
            h.open_menu(current.label());
            assert_eq!(h.click_setting(choice.label(), 0), Some(Command::Click));
            h.frame(vec![]);
            assert_eq!(h.editor.as_ref().unwrap().draft.ticking().sound, choice);
            assert_eq!(
                h.click_setting("Preview", 3),
                cfg!(feature = "audio").then_some(Command::PreviewTicks)
            );
            current = choice;
        }
        let level = h.labels.iter().find(|(s, _)| s == "25%").unwrap().1;
        h.click(level.x - 53., level.y);
        let draft = &h.editor.as_ref().unwrap().draft;
        assert!(draft.ticking().volume > 0.5);
        assert_eq!(draft.volume(), saved.volume());
        assert_eq!(
            h.click_setting("Stop preview", 0),
            cfg!(feature = "audio").then_some(Command::StopPreview)
        );
        h.open_menu(current.label());
        assert_eq!(h.click_setting("Off", 0), Some(Command::Click));
        h.frame(vec![]);
        assert_eq!(h.click_setting("Preview", 3), None);
        assert_eq!(h.click_setting("Cancel", 0), Some(Command::Cancel));
        assert_eq!(h.state.config, saved);
    }
}

#[test]
fn seconds_ticks_stay_reachable_in_a_narrow_dialog() {
    for (family, width) in [
        (ThemeFamily::Cyberpunk, 400.),
        (ThemeFamily::Ruthless, 200.),
    ] {
        let mut h = Harness::new(family);
        h.full_size = egui::vec2(width, 690.);
        h.editor = Some(Editor::new(&h.state.config));
        h.frame(vec![]);
        h.frame(vec![]);
        h.scroll_down(pos2(width / 2., 300.), 900.);
        h.open_menu("Off");
        assert_eq!(h.click_setting("Clockwork tick", 0), Some(Command::Click));
        h.frame(vec![]);
        let level = h.labels.iter().find(|(s, _)| s == "25%").unwrap().1;
        assert!(h.ctx.screen_rect().contains(level), "{family:?} {level:?}");
        h.click(level.x - 40., level.y);
        assert!(h.editor.as_ref().unwrap().draft.ticking().volume > 0.5);
        assert_eq!(
            h.click_setting("Preview", 3),
            cfg!(feature = "audio").then_some(Command::PreviewTicks)
        );
        assert_eq!(h.click_setting("Save", 0), Some(Command::Save));
    }
}

#[test]
fn both_themes_offer_both_alert_banks_but_only_ruthless_can_follow() {
    for family in ThemeFamily::ALL {
        let mut h = Harness::new(family);
        let retro = family == ThemeFamily::Ruthless;
        h.editor = Some(Editor::new(&h.state.config));
        h.frame(vec![]);
        h.frame(vec![]);
        let choice = if retro {
            h.open_menu("Automatic  •  Techno warning");
            SoundChoice::CYBER_START
        } else {
            h.open_menu(&SoundChoice::CYBER_END.display_label(&[]));
            SoundChoice::Game(GameSound::Signature(Corporation::Clockwork))
        };
        let visible = |s: &str| h.labels.iter().any(|(label, _)| label == s);
        assert_eq!(visible("Automatic • Follow corporation"), retro);
        for sound in CyberSound::ALL {
            assert!(visible(sound.label()), "{sound:?}");
        }
        for corp in Corporation::ALL {
            assert!(visible(&GameSound::Signature(corp).label()), "{corp:?}");
            assert!(visible(&GameSound::Warning(corp).label()), "{corp:?}");
        }
        assert!(visible(&GameSound::Title.label()));
        assert_eq!(
            h.click_setting(&choice.display_label(&[]), 0),
            Some(Command::Click)
        );
        let draft = &h.editor.as_ref().unwrap().draft;
        assert_eq!(draft.alert(Cue::End), choice);
        assert_eq!(draft.alert(Cue::Start), h.state.config.alert(Cue::Start));
        h.frame(vec![]);
        assert_eq!(
            h.click_setting("Preview", 1),
            cfg!(feature = "audio").then_some(Command::Preview(Cue::End))
        );
        assert_eq!(h.click_setting("Save", 0), Some(Command::Save));
    }
}

#[test]
fn switching_families_keeps_the_last_alert_in_reach() {
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    h.frame(vec![]);
    h.open_menu(&SoundChoice::CYBER_START.display_label(&[]));
    assert_eq!(
        h.click_setting("Clockwork • Signature", 0),
        Some(Command::Click)
    );
    h.frame(vec![]);
    assert_eq!(
        h.click_setting(ThemeFamily::Ruthless.name(), 0),
        Some(Command::Click)
    );
    h.frame(vec![]);
    h.frame(vec![]);
    h.open_menu("Automatic  •  Techno signature");
    assert_eq!(h.click_setting("Main theme", 0), Some(Command::Click));
    let draft = &h.editor.as_ref().unwrap().draft;
    assert_eq!(draft.alert(Cue::Start), SoundChoice::Game(GameSound::Title));
    assert_eq!(
        draft.sound_start,
        SoundChoice::Game(GameSound::Signature(Corporation::Clockwork))
    );
}

#[test]
fn narrow_settings_keep_custom_clips_and_click_previews_reachable() {
    use crate::model::CustomClip;
    for (family, width) in [
        (ThemeFamily::Cyberpunk, 400.),
        (ThemeFamily::Ruthless, 200.),
    ] {
        let mut h = Harness::new(family);
        h.full_size = egui::vec2(width, 690.);
        let clip = CustomClip {
            id: "import".into(),
            name: format!("{}.wav", "long_filename_".repeat(10)),
            file_path: "unused.wav".into(),
        };
        h.state.config.custom_clips.push(clip.clone());
        h.state.config.sound_start = SoundChoice::CYBER_START;
        h.state.config.ruthless.sound_start = SoundChoice::CYBER_START;
        h.editor = Some(Editor::new(&h.state.config));
        h.frame(vec![]);
        h.frame(vec![]);
        h.scroll_down(pos2(width / 2., 300.), 900.);
        h.open_menu(&SoundChoice::CYBER_START.display_label(&[]));
        let (_, muted) = h.labels.iter().find(|(s, _)| s == "Muted").unwrap();
        h.scroll_down(*muted, 900.);
        // A second copy of the clip name is visible in the library behind the menu.
        let (_, pos) = h
            .labels
            .iter()
            .rev()
            .find(|(s, _)| s == &clip.name)
            .unwrap();
        assert_eq!(h.click(pos.x, pos.y).1, Some(Command::Click));
        assert_eq!(
            h.editor.as_ref().unwrap().draft.alert(Cue::Start),
            SoundChoice::Custom(clip.id)
        );
        h.frame(vec![]);
        let audio = cfg!(feature = "audio");
        assert_eq!(
            h.click_setting("Preview", 0),
            audio.then_some(Command::Preview(Cue::Start))
        );
        assert_eq!(
            h.click_setting("Preview", 2),
            audio.then_some(Command::PreviewClicks)
        );
        assert_eq!(h.click_setting("Save", 0), Some(Command::Save));
    }
}

#[test]
fn cyberpunk_hud_actions_use_the_shared_session_commands() {
    use Action::*;
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    h.mode = Mode::Pinned;
    h.trigger(150., 103., Start);
    h.trigger(47., 103., Request(BreakKind::Short));
    h.trigger(47., 103., SkipWait);
    h.trigger(47., 103., EndBreak);
    h.trigger(253., 103., Interrupt);
    h.trigger(47., 103., Return);
    h.trigger(360., 103., Stop);
    h.trigger(47., 103., Resume);
}

#[test]
fn cyberpunk_resize_retraces_one_clock_between_the_real_layouts() {
    for size in [crate::app::FULL_WINDOW_SIZE, egui::vec2(654., 455.)] {
        let mut h = Harness::new(ThemeFamily::Cyberpunk);
        h.full_size = size;
        h.state.dispatch(Action::Start, 0);
        h.now = 123_000;
        h.frame(vec![]);
        let full = h.cyber_clock.unwrap();
        h.mode = Mode::Pinned;
        h.frame(vec![]);
        let pinned = h.cyber_clock.unwrap();
        let mut path = Vec::new();
        for to_compact in [true, false] {
            for tick in 0..=20 {
                h.resize_frame(to_compact, tick as f32 / 20.);
                let rect = h.cyber_clock.expect("missing live timer");
                assert!(h.ctx.screen_rect().contains_rect(rect), "{rect:?}");
                if to_compact {
                    path.push(rect);
                } else {
                    let back = path[20 - tick];
                    assert!(rect.min.distance(back.min) < 0.1 && rect.max.distance(back.max) < 0.1);
                }
                if tick == 0 || tick == 20 {
                    let (x, y) = if to_compact == (tick == 0) {
                        (size.x - 50., 24.) // Config
                    } else {
                        (360., 51.) // Expand
                    };
                    assert_eq!(h.click(x, y), (None, None));
                }
            }
        }
        assert_eq!(path[0], full);
        assert_eq!(path[20], pinned);
        for step in path.windows(2) {
            let shrink = step[0].height() - step[1].height();
            assert!((-0.1..4.).contains(&shrink), "jump in digit size {step:?}");
        }
    }
}

#[test]
fn cyberpunk_home_fades_before_standby_and_keeps_buttons_at_the_edge() {
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    for (progress, edge) in [
        (0.09, Some(("CONFIG", 60.))),
        (0.5, None),
        (0.91, Some(("EXPAND", 51.))),
    ] {
        h.resize_frame(true, progress);
        assert_eq!(h.cyber_clock.is_some(), progress >= 0.5);
        let screen = h.ctx.screen_rect();
        if let Some((button, inset)) = edge {
            let (_, center) = h.labels.iter().find(|(s, _)| s == button).unwrap();
            assert!((screen.right() - center.x - inset).abs() < 1., "{button}");
        } else {
            assert!(h.cyber_clock.unwrap().center().distance(screen.center()) < 1.);
        }
    }
}

#[test]
fn cyberpunk_resize_preserves_the_scrolled_session() {
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    h.full_size = egui::vec2(654., 455.);
    h.state.dispatch(Action::Start, 0);
    h.frame(vec![Event::PointerMoved(pos2(240., 180.))]);
    assert!(h.cyber_clock.unwrap().top() > 0.);
    h.scroll_down(pos2(240., 180.), 480.);
    let scrolled = h.cyber_clock.unwrap();
    assert!(scrolled.bottom() < 0.);
    h.resize_frame(true, 0.);
    assert_eq!(h.cyber_clock, Some(scrolled));
    for (to_compact, progress) in [(true, 0.25), (true, 1.), (false, 0.75)] {
        h.resize_frame(to_compact, progress);
        let clock = h.cyber_clock.unwrap();
        assert!(clock.top() >= crate::view::title_safe_area(&h.ctx).y - 0.1);
        assert!(h.ctx.screen_rect().contains_rect(clock));
    }
    h.resize_frame(false, 1.);
    assert_eq!(h.cyber_clock, Some(scrolled));
    h.mode = Mode::Full;
    h.frame(vec![]);
    assert_eq!(h.cyber_clock, Some(scrolled));
}

#[test]
fn cyberpunk_resize_tracks_an_expiring_wait_and_accepts_ack_on_arrival() {
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    h.state.config.short_wait_min = 0.01;
    h.state.dispatch(Action::Start, 0);
    h.state.dispatch(Action::Request(BreakKind::Short), 0);
    for tick in 0..=10 {
        h.now = 400 + 40 * tick;
        let effect = h.state.tick(h.now);
        assert_eq!(
            effect,
            if tick == 5 {
                Effect::Alert(Cue::Start)
            } else {
                Effect::None
            }
        );
        h.resize_frame(true, tick as f32 / 10.);
        assert!(h.cyber_clock.is_some(), "{}", h.state.timer(h.now));
        assert_eq!(h.click(150., 103.), (None, None));
    }
    h.mode = Mode::Pinned;
    h.trigger(150., 103., Action::Acknowledge);
    assert_eq!(h.state.timer(h.now), "05:00");
}

#[test]
fn settings_preview_and_cancel_leave_the_running_timer_untouched() {
    use Action::*;
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.dispatch(Start, 0);
    h.state.dispatch(Request(BreakKind::Short), 500);
    h.now = 1_000;
    let saved = h.state.config.clone();
    h.trigger(1000., 68., Settings);
    h.editor = Some(Editor::new(&saved));
    h.frame(vec![]);
    h.frame(vec![]);
    h.click_setting("CRT scanlines", 0);
    h.click_setting("Animations", 0);
    h.click_setting("News artwork", 0);
    h.open_menu(ClickSet::Ruthless.label());
    assert_eq!(h.click_setting("Muted", 0), Some(Command::Click));
    let draft = &h.editor.as_ref().unwrap().draft.ruthless;
    assert!(
        !draft.scanlines && draft.motion && !draft.news_art && draft.clicks == ClickSet::Muted,
        "{draft:?}"
    );
    let audio = cfg!(feature = "audio");
    assert_eq!(
        h.click_setting("Preview", 0),
        audio.then_some(Command::Preview(Cue::Start))
    );
    assert_eq!(
        h.click_setting("Preview", 1),
        audio.then_some(Command::Preview(Cue::End))
    );
    assert_eq!(
        h.click_setting("Stop preview", 0),
        audio.then_some(Command::StopPreview)
    );
    assert_eq!(h.click_setting("Cancel", 0), Some(Command::Cancel));
    h.editor = None;
    assert_eq!(h.state.config, saved);
    assert_eq!(h.state.timer(60_500), "02:00");
}

#[test]
fn zoomed_ruthless_keeps_both_header_buttons_beside_the_artwork() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    // The narrowest Mac window at 125% and 200% zoom.
    for width in [320., 200.] {
        h.full_size = egui::vec2(width, 440.);
        h.trigger(width - 46., 53., Action::TogglePin);
        h.trigger(width - 46., 89., Action::Settings);
        assert_eq!(h.title_card.is_some(), width == 320.);
        if let Some((_, card)) = h.title_card {
            assert!(card.right() < width - 84.);
        }
    }
}

#[test]
fn zoomed_ruthless_keeps_the_picker_and_report_operable() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.full_size = egui::vec2(200., 1152.);
    h.trigger(110., 1014., Action::Select(Corporation::Evil));
    h.trigger(95., 526., Action::Start);
    h.now = 46 * 60_000;
    h.trigger(124., 630., Action::CopyReport);
    let x_label = |text| h.labels.iter().any(|(s, pos)| s == text && pos.x > 50.);
    assert!(x_label("23m"));
    assert!(!x_label("34.5m"));
    h.trigger(140., 562., Action::Stop);
    h.trigger(60., 530., Action::Resume);
    assert_eq!(h.state.phase(), SessionPhase::Work);
}

#[test]
fn all_corporations_support_live_switching_and_pinning() {
    use Action::*;
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.corporation = Corporation::ALL[0];
    h.state.dispatch(Start, 0);
    h.now = 885_000;
    for corporation in Corporation::ALL {
        h.mode = Mode::Full;
        assert_eq!(h.state.config.ruthless.corporation, corporation);
        h.trigger(700., 70., Select(corporation.cycle(1)));
        h.mode = Mode::Pinned;
        h.trigger(365., 62., TogglePin);
        assert_eq!(h.state.timer(h.now), "00:14:45");
    }
    assert_eq!(h.state.config.ruthless.corporation, Corporation::Clockwork);
}

#[test]
fn cyberpunk_full_screen_distinguishes_equal_break_durations() {
    use Action::*;
    let mut h = Harness::new(ThemeFamily::Cyberpunk);
    h.state.config.long_break_min = h.state.config.short_break_min;
    h.state.dispatch(Start, 0);
    h.trigger(325., 615., Request(BreakKind::Long));
    assert_eq!(h.state.timer(0), "15:00");
    h.now = 900_000;
    assert_eq!(h.state.tick(h.now), Effect::Alert(Cue::Start));
    h.trigger(180., 299., Acknowledge);
    assert_eq!(h.state.timer(h.now), "05:00");
}

#[test]
fn selecting_a_fixed_game_cue_overrides_only_that_event() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    h.frame(vec![]);
    h.open_menu("Automatic  •  Techno signature");
    h.click_setting("Clockwork • Warning", 0);
    h.frame(vec![]);
    h.click(756., 145.);
    let draft = &h.editor.as_ref().unwrap().draft;
    assert_eq!(draft.ruthless.corporation, Corporation::Organic);
    assert_eq!(
        draft.alert(Cue::Start),
        SoundChoice::Game(GameSound::Warning(Corporation::Clockwork))
    );
    assert_eq!(
        draft.alert(Cue::End),
        SoundChoice::Game(GameSound::Warning(Corporation::Organic))
    );
    assert_eq!(
        h.state.config.ruthless.sound_start,
        SoundChoice::FollowTheme
    );
}

#[test]
fn both_ruthless_layouts_accept_live_commands_mid_animation() {
    use Action::*;
    for mode in [Mode::Full, Mode::Pinned] {
        let mut h = Harness::new(ThemeFamily::Ruthless);
        h.mode = mode;
        h.state.config.ruthless.motion = true;
        h.state.dispatch(Start, 0);
        h.frame(vec![]);
        let compact = matches!(mode, Mode::Pinned);
        let (interrupt_x, resume_x, y) = if compact {
            (258., 100., 110.)
        } else {
            (145., 125., 613.)
        };
        h.trigger(interrupt_x, y, Interrupt);
        h.trigger(resume_x, if compact { y } else { 580. }, Return);
        assert_eq!(h.state.phase(), SessionPhase::Work);
        assert_eq!(h.title_card.is_some(), !compact);
    }
}

#[test]
fn pinned_phase_change_sweeps_the_lcd_once_and_leaves_the_toolbar_still() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.mode = Mode::Pinned;
    h.state.config.ruthless.motion = true;
    h.state.dispatch(Action::Start, 0);
    h.frame(vec![]);
    let toolbar = |h: &Harness| {
        h.labels
            .iter()
            .filter(|(s, _)| s.starts_with(crate::APP_NAME))
            .cloned()
            .collect::<Vec<_>>()
    };
    let before = toolbar(&h);
    assert!(!before.is_empty());
    assert!(h.sweeps.is_empty());

    // The LCD starts below the title strip. Expand occupies x >= 330.
    let lcd = Rect::from_min_max(pos2(9., 38.), pos2(330., 91.));
    let mut last_y = lcd.top();
    h.state.dispatch(Action::Interrupt, 0);
    for ms in [0, 110, 230, 350] {
        h.now = ms;
        h.frame(vec![]);
        assert_eq!(toolbar(&h), before);
        assert_eq!(h.sweeps.len(), 1, "{:?}", h.sweeps);
        let line = h.sweeps[0];
        assert!(lcd.contains_rect(line) && line.width() > 280., "{line:?}");
        assert!(line.top() > last_y);
        last_y = line.top();
    }
    h.now = 500;
    h.frame(vec![]);
    assert!(h.sweeps.is_empty());
}

#[test]
fn instant_pin_and_expand_also_cancel_active_sweeps() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.motion = true;
    h.state.dispatch(Action::Start, 0);
    h.now = 30 * 60_000;
    h.frame(vec![]);
    // Hosts without native resize animation go straight to the next layout.
    for (action, mode) in [
        (Action::Interrupt, Mode::Pinned),
        (Action::Return, Mode::Full),
    ] {
        h.state.dispatch(action, h.now);
        h.frame(vec![]);
        assert_eq!(h.sweeps.len(), 1);
        h.now += 100;
        h.mode = mode;
        h.frame(vec![]);
        assert!(h.sweeps.is_empty());
    }
}

#[test]
fn resizing_keeps_the_clock_live_without_dispatching_background_buttons() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.config.ruthless.motion = true;
    h.state.config.short_wait_min = 0.01;
    h.state.dispatch(Action::Start, 0);
    h.frame(vec![]);
    h.state.dispatch(Action::Request(BreakKind::Short), 0);
    h.frame(vec![]);
    assert_eq!(h.sweeps.len(), 1);
    // Pin during the wait sweep. The break becomes ready mid-expansion.
    for to_compact in [true, false] {
        for tick in 0..=10 {
            h.now += 40;
            h.state.tick(h.now);
            h.resize_frame(to_compact, tick as f32 / 10.);
            assert!(h.sweeps.is_empty(), "resize at {} ms", h.now);
            let clock = h.state.timer(h.now);
            let digits = clock.bytes().filter(u8::is_ascii_digit).count();
            assert_eq!(
                h.clock_segments,
                7 * digits,
                "expected one clock at {clock}"
            );
            if tick == 0 || tick == 10 {
                // The endpoint controls are visible but must not be active.
                let (x, y) = if to_compact == (tick == 0) {
                    (140., 560.)
                } else {
                    (48., 112.)
                };
                assert_eq!(h.click(x, y), (None, None));
            }
        }
        h.mode = if to_compact { Mode::Pinned } else { Mode::Full };
        h.frame(vec![]);
        assert!(h.sweeps.is_empty(), "leftover sweep at {} ms", h.now);
    }
    assert_eq!(h.state.phase(), SessionPhase::BreakReady);
    h.trigger(260., 575., Action::Acknowledge);
    assert_eq!(h.state.timer(h.now), "05:00");
}

#[test]
fn ruthless_upgrade_fields_accept_tab_paste_and_save_without_enter() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    h.frame(vec![]);
    h.click_setting("5.0", 0);
    for (index, text) in ["0.5", "1.25", "1.75", "2.5"].into_iter().enumerate() {
        h.frame(vec![Event::Paste(text.into())]);
        if index < 3 {
            for pressed in [true, false] {
                h.frame(vec![Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
        }
    }
    assert_eq!(h.click_setting("Save", 0), Some(Command::Save));
    let mut expected = h.state.config.clone();
    expected.ruthless.upgrade_minutes = [0.5, 1.25, 1.75, 2.5];
    assert_eq!(h.editor.unwrap().draft, expected);
}

#[test]
fn narrow_ruthless_settings_keep_all_four_upgrade_fields_editable() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.full_size = egui::vec2(200., 690.);
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    h.frame(vec![]);
    for (label, minutes) in [
        ("5.0", "0.25"),
        ("10.0", "1.5"),
        ("15.0", "2.75"),
        ("20.0", "4"),
    ] {
        h.click_setting(label, 0);
        h.frame(vec![Event::Text(minutes.into())]);
    }
    assert_eq!(h.click_setting("Save", 0), Some(Command::Save));
    assert_eq!(
        h.editor.unwrap().draft.ruthless.upgrade_minutes,
        [0.25, 1.5, 2.75, 4.]
    );
}

#[test]
fn invalid_upgrade_text_leaves_the_schedule_intact() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    h.frame(vec![]);
    h.click_setting("10.0", 0);
    h.frame(vec![Event::Text("oops".into())]);
    h.click_setting("15.0", 0);
    h.frame(vec![Event::Text("NaN".into())]);
    assert_eq!(h.click_setting("Save", 0), Some(Command::Save));
    assert_eq!(h.editor.unwrap().draft, h.state.config);
}

#[test]
fn a_draft_upgrade_time_previews_the_countdown_and_cancel_restores_it() {
    let mut h = Harness::new(ThemeFamily::Ruthless);
    h.state.dispatch(Action::Start, 0);
    h.now = 2 * 60_000;
    h.editor = Some(Editor::new(&h.state.config));
    h.frame(vec![]);
    h.frame(vec![]);
    h.click_setting("20.0", 0);
    h.frame(vec![Event::Text("3".into())]);
    assert_eq!(
        h.editor.as_ref().unwrap().draft.ruthless.upgrade_minutes,
        [5., 10., 15., 20.]
    );
    h.frame(vec![Event::Text("0.25".into())]);
    // Losing focus commits 30.25. The partial '3' must leave earlier upgrades alone.
    h.click_setting("5.0", 0);
    assert_eq!(
        h.editor.as_ref().unwrap().draft.ruthless.upgrade_minutes,
        [5., 10., 15., 30.25]
    );
    h.frame(vec![Event::Text("8.5".into())]);
    h.frame(vec![Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    h.frame(vec![]);
    assert_eq!(
        h.editor.as_ref().unwrap().draft.ruthless.upgrade_minutes,
        [8.5, 10., 15., 30.25]
    );
    assert!(h
        .labels
        .iter()
        .any(|(label, _)| label == "Office upgrade in 06:30"));
    assert_eq!(h.click_setting("Cancel", 0), Some(Command::Cancel));
    h.editor = None;
    h.frame(vec![]);
    assert!(h
        .labels
        .iter()
        .any(|(label, _)| label == "Office upgrade in 03:00"));
}

//! The application host owns platform effects and window lifetime. A renderer gets
//! an immutable View and can only request an action through the shared controller.
use crate::audio::AudioEngine;
use crate::controller::{Action, Controller, Effect};
use crate::demo;
use crate::macos_window::{minimize_window, resize_anchored};
use crate::model::{now_millis, AppConfig, ClickKind, Cue, SessionPhase, SoundChoice};
use crate::settings::{self, Editor};
use crate::storage::{load_state, remove_custom_clip_file, save_state};
use crate::theme::{apply_visuals, configure_fonts, Palette};
use crate::view::{ease, Mode, View};
use crate::APP_NAME;
use egui::{Context, Vec2, ViewportCommand, WindowLevel};
use std::time::{Duration, Instant};

pub const FULL_WINDOW_SIZE: Vec2 = Vec2::new(1080.0, 690.0);
pub const COMPACT_HUD_SIZE: Vec2 = Vec2::new(424.0, 140.0);
pub const MIN_WINDOW_SIZE: Vec2 = Vec2::new(400.0, 132.0);
const WINDOW_TRANSITION_SECS: f32 = 0.40;
const SESSION_INTERVAL: Duration = Duration::from_millis(200);

fn session_interval(state: &Controller, mode: Mode, now_ms: i64) -> Duration {
    if let Some(countdown) = state.countdown() {
        // Countdown digits round up. Wake at the next digit change, including
        // the alert deadline, even after resuming a fraction of a second.
        let remaining = (countdown.phase_end_ms - now_ms).max(1);
        let next_digit = (remaining - 1) % 1000 + 1;
        return SESSION_INTERVAL.min(Duration::from_millis(next_digit as u64));
    }
    if let (Mode::Pinned, Some(session)) = (mode, &state.active_session) {
        // The HUD has no live report. While working only the digits change.
        if session.phase == SessionPhase::Work {
            let elapsed = session.record.tracked_ms(now_ms);
            return Duration::from_millis(1000 - (elapsed % 1000) as u64);
        }
    }
    SESSION_INTERVAL
}

fn action_sound(action: Action) -> ClickKind {
    use Action::*;
    match action {
        Start | Resume | Acknowledge | Return | SkipWait => ClickKind::Confirm,
        CancelWait | EndBreak | Interrupt | Stop => ClickKind::Back,
        Request(_) | CopyReport | Select(_) | Settings | TogglePin => ClickKind::Select,
    }
}

// Read modifiers at key-down. A quick tap can release them before this paint,
// and holding P should not repeatedly reverse the animation or replay clicks.
fn pin_shortcut(event: &egui::Event) -> bool {
    matches!(event, egui::Event::Key {
        key: egui::Key::P,
        pressed: true,
        repeat: false,
        modifiers,
        ..
    } if modifiers.command && modifiers.shift)
}

fn compact_size(zoom: f32) -> Vec2 {
    (COMPACT_HUD_SIZE * zoom).max(MIN_WINDOW_SIZE)
}

struct WindowTransition {
    last_update: Instant,
    elapsed: f32,
    start_size: Vec2,
    target_size: Vec2,
}

impl WindowTransition {
    fn new(start_size: Vec2, target_size: Vec2) -> Self {
        Self {
            last_update: Instant::now(),
            elapsed: 0.,
            start_size,
            target_size,
        }
    }

    fn advance(&mut self, now: Instant, current: Vec2) -> Option<Vec2> {
        // A slow first paint (e.g. loading a texture) mustn't skip the animation.
        self.elapsed += (now - self.last_update).as_secs_f32().min(1. / 30.);
        self.last_update = now;
        let progress = (self.elapsed / WINDOW_TRANSITION_SECS).min(1.);
        let curve = ease(progress);
        let size = (self.start_size + (self.target_size - self.start_size) * curve).round();
        (size != current.round()).then_some(size)
    }
}

pub struct ChronoApp {
    state: Controller,
    audio: AudioEngine,
    is_demo: bool,
    pinned_compact: bool,
    expanded_size: Vec2,
    window_zoom: f32,
    window_transition: Option<WindowTransition>,
    editor: Option<Editor>,
    copied_until: Option<Instant>,
    last_title: String,
    palette: Palette,
}

impl ChronoApp {
    pub fn new_with_demo(cc: &eframe::CreationContext<'_>, demo: Option<&str>) -> Self {
        let ctx = &cc.egui_ctx;
        let state = if let Some(mode) = demo {
            let mut state = Controller::default();
            demo::setup(&mut state, mode, now_millis());
            state
        } else {
            let persisted = load_state();
            Controller {
                config: persisted.config,
                last_session: persisted.last_session,
                active_session: None,
            }
        };
        let pinned_compact = demo.is_some_and(|d| d.ends_with("compact"));
        if pinned_compact {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        }
        let editor = demo
            .filter(|d| d.ends_with("config"))
            .map(|_| Editor::new(&state.config));
        let palette = Palette::for_config(&state.config);
        configure_fonts(ctx);
        apply_visuals(ctx, &palette);
        Self {
            state,
            audio: AudioEngine::new(),
            is_demo: demo.is_some(),
            pinned_compact,
            expanded_size: FULL_WINDOW_SIZE,
            window_zoom: ctx.zoom_factor(),
            window_transition: None,
            editor,
            copied_until: None,
            last_title: String::new(),
            palette,
        }
    }

    fn save(&self) {
        if !self.is_demo {
            if let Err(err) = save_state(&self.state.config, &self.state.last_session) {
                eprintln!("Unable to save session: {err}");
            }
        }
    }

    fn persist_active_session_on_exit(&mut self) {
        self.cancel_settings();
        let now_ms = now_millis();
        if self.state.finish(now_ms) == Effect::Save {
            self.audio.sync_ticks(&self.state, now_ms);
            self.audio.stop_loop();
            self.save();
        }
    }

    fn start_alert(&mut self, cue: Cue) {
        let config = &self.state.config;
        self.audio
            .start_loop(&config.alert(cue), &config.custom_clips, config.volume());
    }

    fn dispatch(&mut self, action: Action, now_ms: i64, ctx: &Context) {
        self.audio.click(&self.state.config, action_sound(action));
        let previous_alert = self
            .state
            .pending_alert()
            .map(|cue| self.state.config.alert(cue));
        match self.state.dispatch(action, now_ms) {
            Effect::None => {}
            Effect::Alert(cue) => self.start_alert(cue),
            Effect::Silence => self.audio.stop_loop(),
            Effect::Save => {
                self.save();
                if let Some(cue) = self.state.pending_alert() {
                    // Selecting a corporation only changes automatic sounds.
                    if previous_alert != Some(self.state.config.alert(cue)) {
                        self.start_alert(cue);
                    }
                }
            }
            Effect::Copy(text) => {
                if arboard::Clipboard::new()
                    .and_then(|mut c| c.set_text(text))
                    .is_ok()
                {
                    self.copied_until = Some(Instant::now() + Duration::from_secs(2));
                }
            }
            Effect::OpenSettings => self.editor = Some(Editor::new(&self.state.config)),
            Effect::TogglePin => self.apply_pin_toggle(ctx),
        }
        ctx.request_repaint();
    }

    // Imported files belong to the draft until Save. Removing an existing clip
    // only deletes the app-managed copy if the user confirms the settings.
    fn cancel_settings(&mut self) {
        if let Some(editor) = self.editor.take() {
            self.audio.stop_preview();
            discard_removed(&editor.draft, &self.state.config);
        }
    }

    fn settings_command(&mut self, cmd: settings::Command) {
        use settings::Command;
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let draft = &mut editor.draft;
        // Audition settings at the draft volume. Leave previews on their
        // own so the click never masks the start of an alert or custom clip.
        match cmd {
            Command::Save => self.audio.click(draft, ClickKind::Confirm),
            Command::Cancel | Command::Remove(_) => self.audio.click(draft, ClickKind::Back),
            Command::Click | Command::Reset | Command::Import => {
                self.audio.click(draft, ClickKind::Select)
            }
            Command::Preview(_)
            | Command::PreviewClicks
            | Command::PreviewTicks
            | Command::Play(_)
            | Command::StopPreview => {}
        }
        match cmd {
            Command::Click => {}
            Command::Save => {
                self.audio.stop_preview();
                if !self.is_demo {
                    if let Err(err) = save_state(draft, &self.state.last_session) {
                        editor.error = Some(format!("Cannot save settings: {err}"));
                        return;
                    }
                }
                let old =
                    std::mem::replace(&mut self.state.config, self.editor.take().unwrap().draft);
                discard_removed(&old, &self.state.config);
                if let Some(cue) = self.state.pending_alert() {
                    if old.volume() != self.state.config.volume()
                        || old.alert(cue) != self.state.config.alert(cue)
                    {
                        self.start_alert(cue);
                    }
                }
            }
            Command::Cancel => self.cancel_settings(),
            Command::Reset => {
                self.audio.stop_preview();
                draft.reset_selected();
            }
            Command::StopPreview => self.audio.stop_preview(),
            Command::PreviewClicks => self.audio.preview_clicks(draft),
            Command::PreviewTicks => self.audio.preview_ticks(draft),
            Command::Preview(cue) => {
                self.audio
                    .play(&draft.alert(cue), &draft.custom_clips, draft.volume())
            }
            Command::Play(id) => self.audio.play(
                &SoundChoice::Custom(id),
                &draft.custom_clips,
                draft.volume(),
            ),
            Command::Remove(id) => {
                if let Some(clip) = draft.custom_clips.iter().find(|c| c.id == id) {
                    if !self.state.config.custom_clips.contains(clip) {
                        remove_custom_clip_file(clip);
                    }
                }
                draft.forget_clip(&id);
            }
            Command::Import if self.is_demo => {
                editor.error = Some("Open the app outside demo mode to import a file.".into());
            }
            Command::Import => {
                #[cfg(feature = "file-dialog")]
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Select custom audio clip")
                    .add_filter("Audio files", &["wav", "mp3", "ogg", "flac", "m4a", "aac"])
                    .pick_file()
                {
                    match crate::storage::import_custom_clip(&path) {
                        Ok(clip) => {
                            draft.custom_clips.push(clip);
                            editor.error = None;
                        }
                        Err(err) => editor.error = Some(err),
                    }
                }
                #[cfg(not(feature = "file-dialog"))]
                {
                    editor.error = Some("File dialog disabled in this build.".into());
                }
            }
        }
    }

    fn update_window_title(&mut self, ctx: &Context, now_ms: i64) {
        let phase = match self.state.phase() {
            SessionPhase::Idle => "Focus Terminal",
            SessionPhase::Work => "WORK",
            SessionPhase::Waiting => "WAIT",
            SessionPhase::BreakReady => "ACK BREAK",
            SessionPhase::Break => "BREAK",
            SessionPhase::BreakDone => "ACK WORK",
            SessionPhase::Interrupted => "INT",
        };
        let title = if self.state.active_session.is_some() {
            format!("[{phase} {}] {APP_NAME}", self.state.timer(now_ms))
        } else {
            format!("{APP_NAME} — {phase}")
        };
        // Sending a viewport command schedules another frame, even for identical titles.
        if title != self.last_title {
            self.last_title.clone_from(&title);
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }

    fn apply_pin_toggle(&mut self, ctx: &Context) {
        self.pinned_compact = !self.pinned_compact;

        // Keep the saved size in native window points, independent of UI zoom.
        let zoom = ctx.zoom_factor();
        let current_size = ctx.screen_rect().size() * zoom;
        let target_size = if self.pinned_compact {
            if self.window_transition.is_none() {
                self.expanded_size = current_size;
            }
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
            compact_size(zoom)
        } else {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::Resizable(true));
            self.expanded_size
        };

        if cfg!(target_os = "macos") {
            self.window_transition = Some(WindowTransition::new(current_size, target_size));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(target_size / zoom));
            ctx.send_viewport_cmd(ViewportCommand::Resizable(!self.pinned_compact));
        }
    }

    fn window_mode(&mut self, ctx: &Context, frame: &eframe::Frame) -> Mode {
        let zoom = ctx.zoom_factor();
        let resize = |size| {
            if !resize_anchored(frame, size) {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size / zoom));
            }
        };
        // A pinned window is not user-resizable. When the user zooms in,
        // expand it to fit the larger controls without changing the saved size.
        if self.window_zoom != zoom {
            self.window_zoom = zoom;
            if self.pinned_compact {
                if let Some(tr) = self.window_transition.as_mut() {
                    tr.target_size = compact_size(zoom);
                } else {
                    resize(compact_size(zoom));
                }
            }
        }
        let destination = if self.pinned_compact {
            Mode::Pinned
        } else {
            Mode::Full
        };
        let Some(tr) = self.window_transition.as_mut() else {
            return destination;
        };
        ctx.request_repaint();
        let current = ctx.screen_rect().size() * zoom;
        if let Some(size) = tr.advance(Instant::now(), current) {
            resize(size);
        }
        let t = tr.elapsed / WINDOW_TRANSITION_SECS;
        let arrived = current.round() == tr.target_size.round();
        // Allow a few extra frames for AppKit to deliver the final resize.
        if t < 1. || (!arrived && t < 1.2) {
            return Mode::Transition {
                progress: t.min(1.),
                to_compact: self.pinned_compact,
                expanded_size: self.expanded_size / zoom,
                compact_size: compact_size(zoom) / zoom,
            };
        }
        if !arrived {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(tr.target_size / zoom));
        }
        if self.pinned_compact {
            ctx.send_viewport_cmd(ViewportCommand::Resizable(false));
        }
        self.window_transition = None;
        destination
    }
}

fn discard_removed(old: &AppConfig, new: &AppConfig) {
    for clip in &old.custom_clips {
        if !new.custom_clips.contains(clip) {
            remove_custom_clip_file(clip);
        }
    }
}

impl eframe::App for ChronoApp {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        let now_ms = now_millis();
        if let Effect::Alert(cue) = self.state.tick(now_ms) {
            self.start_alert(cue);
        }
        if ctx.input(|i| {
            i.modifiers.command
                && !i.modifiers.shift
                && !i.modifiers.alt
                && i.key_pressed(egui::Key::M)
        }) && !minimize_window(frame)
        {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if self.editor.is_none() && ctx.input(|i| i.events.iter().any(pin_shortcut)) {
            self.dispatch(Action::TogglePin, now_ms, ctx);
        }

        let mode = self.window_mode(ctx, frame);
        self.update_window_title(ctx, now_ms);
        let copied = self.copied_until.is_some_and(|t| t > Instant::now());
        if self.state.active_session.is_some() || copied {
            // egui subtracts one predicted frame from delayed requests.
            // A timer tick must observe the new time, or it will repeatedly
            // wake and render the old digits just before every boundary.
            let lead = ctx.input(|i| Duration::from_secs_f32(i.predicted_dt));
            ctx.request_repaint_after(session_interval(&self.state, mode, now_ms) + lead);
        }
        let config = self
            .editor
            .as_ref()
            .map_or(&self.state.config, |e| &e.draft);
        let colors = Palette::for_config(config);
        if colors != self.palette
            || ctx.style().visuals.panel_fill != colors.bg
            || !ctx.style().visuals.dark_mode
        {
            self.palette = colors;
            apply_visuals(ctx, &self.palette);
        }
        let view = View {
            state: &self.state,
            config,
            palette: &self.palette,
            mode,
            now_ms,
            copied,
        };
        let action = view.show(ctx);
        if let Some(editor) = &mut self.editor {
            if let Some(command) = settings::show(ctx, editor, &self.palette) {
                self.settings_command(command);
                ctx.request_repaint();
            }
        } else if let Some(action) = action {
            self.dispatch(action, now_ms, ctx);
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            self.persist_active_session_on_exit();
        }
        // Apply timer actions and saved settings together, never a draft change.
        self.audio.sync_ticks(&self.state, now_ms);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist_active_session_on_exit();
    }
}

impl Drop for ChronoApp {
    fn drop(&mut self) {
        self.persist_active_session_on_exit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_wakes_for_digits_and_alerts_across_an_interruption() {
        use crate::model::BreakKind;
        let mut state = Controller::default();
        state.dispatch(Action::Start, 0);
        assert_eq!(
            session_interval(&state, Mode::Pinned, 1_250),
            Duration::from_millis(750)
        );
        state.dispatch(Action::Request(BreakKind::Short), 0);
        assert_eq!(session_interval(&state, Mode::Full, 0), SESSION_INTERVAL);
        assert_eq!(
            session_interval(&state, Mode::Full, 930),
            Duration::from_millis(70)
        );
        state.dispatch(Action::Interrupt, 179_923);
        assert_eq!(
            session_interval(&state, Mode::Full, 180_001),
            SESSION_INTERVAL
        );
        state.dispatch(Action::Return, 181_008);
        assert_eq!(
            session_interval(&state, Mode::Full, 181_008),
            Duration::from_millis(77)
        );
        assert_eq!(state.tick(181_085), Effect::Alert(Cue::Start));
        assert_eq!(
            session_interval(&state, Mode::Full, 181_085),
            SESSION_INTERVAL
        );
        state.dispatch(Action::Acknowledge, 181_100);
        assert_eq!(
            session_interval(&state, Mode::Full, 481_099),
            Duration::from_millis(1)
        );
        assert_eq!(state.tick(481_100), Effect::Alert(Cue::End));
        assert_eq!(
            session_interval(&state, Mode::Full, 481_100),
            SESSION_INTERVAL
        );
    }

    #[test]
    fn the_pin_shortcut_only_fires_on_a_fresh_command_shift_p_press() {
        let key = |pressed, repeat, modifiers| egui::Event::Key {
            key: egui::Key::P,
            physical_key: None,
            pressed,
            repeat,
            modifiers,
        };
        let chord = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        assert!(pin_shortcut(&key(true, false, chord)));
        assert!(!pin_shortcut(&key(true, true, chord)));
        assert!(!pin_shortcut(&key(false, false, chord)));
        assert!(!pin_shortcut(&key(true, false, egui::Modifiers::COMMAND)));
        assert!(!pin_shortcut(&key(true, false, egui::Modifiers::SHIFT)));
    }

    #[test]
    fn the_pinned_timer_has_room_for_its_controls_at_different_zoom_levels() {
        assert_eq!(compact_size(1.), COMPACT_HUD_SIZE);
        for zoom in [0.5, 0.8, 1., 1.25, 1.5, 2.] {
            let size = compact_size(zoom);
            assert!(size.x >= MIN_WINDOW_SIZE.x && size.y >= MIN_WINDOW_SIZE.y);
            let layout = size / zoom;
            assert!(layout.x >= COMPACT_HUD_SIZE.x && layout.y >= COMPACT_HUD_SIZE.y);
        }
    }

    #[test]
    fn a_reversal_follows_the_presented_window_even_if_the_animation_restarts() {
        let presented = egui::lerp(COMPACT_HUD_SIZE..=FULL_WINDOW_SIZE, 0.25);
        for to_compact in [true, false] {
            let mode = |expanded_size| Mode::Transition {
                progress: 0.1,
                to_compact,
                expanded_size,
                compact_size: COMPACT_HUD_SIZE,
            };
            assert_eq!(mode(FULL_WINDOW_SIZE).openness(presented), 0.25);
            // With identical endpoints there is no distance to measure.
            assert_eq!(
                mode(COMPACT_HUD_SIZE).openness(COMPACT_HUD_SIZE),
                if to_compact { 0.9 } else { 0.1 }
            );
        }
    }

    #[test]
    fn pin_and_expand_advance_smoothly_even_after_a_slow_first_paint() {
        let desktop = Vec2::new(926., 619.);
        for (mut current, target) in [(desktop, COMPACT_HUD_SIZE), (COMPACT_HUD_SIZE, desktop)] {
            let mut transition = WindowTransition::new(current, target);
            let mut now = transition.last_update;
            assert_eq!(transition.advance(now, current), None);
            // Even a slow initial paint shouldn't jump straight to the final frame.
            now += Duration::from_millis(230);
            let mut steps = 0;
            for _ in 0..60 {
                let next = transition.advance(now, current);
                if let Some(size) = next {
                    assert!((target - size).length() < (target - current).length());
                    current = size;
                    steps += 1;
                }
                now += Duration::from_millis(10);
            }
            assert!(steps >= 30);
            assert_eq!(current, target);
        }
    }
}

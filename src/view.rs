//! Common input to a theme. Renderers borrow the controller immutably and return
//! an Action. Only the settings preview can differ from the saved configuration.
use crate::controller::{Action, Controller};
use crate::model::{format_break_title, AppConfig, BreakKind, SessionPhase, ThemeFamily};
use crate::theme::Palette;
use crate::{cyberpunk, ruthless};

/// Reserve the top left of the content for macOS window buttons. Their frames
/// occupy x = 9..69, y = 9..23 native points, independent of egui zoom.
pub fn title_safe_area(ctx: &egui::Context) -> egui::Vec2 {
    let inset = egui::vec2(79., 32.);
    if cfg!(target_os = "macos") {
        inset / ctx.zoom_factor().min(1.)
    } else {
        inset
    }
}

#[derive(Clone, Copy)]
pub enum Mode {
    Full,
    Pinned,
    Transition {
        progress: f32,
        to_compact: bool,
        /// Endpoint sizes in the same logical points as the current viewport.
        expanded_size: egui::Vec2,
        compact_size: egui::Vec2,
    },
}

/// Both themes follow the size AppKit has actually presented. A second
/// shortcut during a resize must retrace the path, even on a delayed frame.
impl Mode {
    pub fn openness(self, size: egui::Vec2) -> f32 {
        match self {
            Self::Full => 1.,
            Self::Pinned => 0.,
            Self::Transition {
                expanded_size,
                compact_size,
                progress,
                to_compact,
            } => {
                let delta = expanded_size - compact_size;
                if delta.length_sq() < 1. {
                    // A manually resized full window can be the size of the HUD.
                    return if to_compact { 1. - progress } else { progress };
                }
                ((size - compact_size).dot(delta) / delta.length_sq()).clamp(0., 1.)
            }
        }
    }
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Fraction of the resize occupied by the controls at each end.
pub const RESIZE_FADE: f32 = 0.18;

/// Fade the controls at the two ends of the trip, leaving the clock visible.
pub fn resize_fade(opened: f32) -> f32 {
    ease(opened.min(1. - opened) / RESIZE_FADE)
}

#[derive(Clone, Copy)]
pub struct View<'a> {
    pub state: &'a Controller,
    pub config: &'a AppConfig,
    pub palette: &'a Palette,
    pub mode: Mode,
    pub now_ms: i64,
    pub copied: bool,
}

impl Palette {
    pub fn for_config(config: &AppConfig) -> Self {
        match config.family {
            ThemeFamily::Cyberpunk => cyberpunk::palette(config.theme),
            ThemeFamily::Ruthless => ruthless::palette(config.ruthless.corporation),
        }
    }
}

impl View<'_> {
    pub fn show(self, ctx: &egui::Context) -> Option<Action> {
        match self.config.family {
            ThemeFamily::Cyberpunk => cyberpunk::show(ctx, self),
            ThemeFamily::Ruthless => ruthless::show(ctx, self),
        }
    }

    pub fn control_label(&self, action: Action, compact: bool) -> String {
        use Action::*;
        match action {
            Start if self.state.last_session.is_some() && compact => "New",
            Start if self.state.last_session.is_some() => "New session",
            Start if compact => "Start",
            Start => "Start session",
            Resume if compact => "Resume",
            Resume => "Resume session",
            Request(kind) => {
                let min = match kind {
                    BreakKind::Short => self.config.short_break_min,
                    BreakKind::Long => self.config.long_break_min,
                };
                let title = format_break_title(min);
                let same_title = format_break_title(self.config.short_break_min)
                    == format_break_title(self.config.long_break_min);
                let short = title.trim_end_matches(" BREAK");
                return match (compact, same_title) {
                    (true, true) => match kind {
                        BreakKind::Short => format!("Short {short}"),
                        BreakKind::Long => format!("Long {short}"),
                    },
                    (false, true) => match kind {
                        BreakKind::Short => format!("Short • {title}"),
                        BreakKind::Long => format!("Long • {title}"),
                    },
                    _ => title,
                };
            }
            SkipWait => "Skip wait",
            CancelWait if compact => "Cancel",
            CancelWait => "Cancel wait",
            Acknowledge if self.state.phase() == SessionPhase::BreakReady => {
                let duration = self
                    .state
                    .active_session
                    .as_ref()
                    .and_then(|s| s.pending_break.as_ref())
                    .map(|b| format_break_title(b.break_ms as f64 / 60_000.0))
                    .unwrap_or_default();
                return format!("Start {duration}");
            }
            Acknowledge => "Resume work",
            EndBreak => "End break",
            Interrupt => "Interrupt",
            Return => self
                .state
                .active_session
                .as_ref()
                .map_or("Resume work", |s| s.resume_from_interrupt_label()),
            Stop if compact => "Stop",
            Stop => "Stop session",
            CopyReport if self.copied => "Copied",
            CopyReport => "Copy report",
            Select(c) => c.name(),
            Settings => "Settings",
            TogglePin if compact => "Expand",
            TogglePin => "Pin HUD",
        }
        .to_string()
    }
}

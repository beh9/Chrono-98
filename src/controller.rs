//! Platform-independent timer commands. Both window sizes, all renderers and keyboard
//! shortcuts use this boundary. Only the host performs I/O in response to effects.
use crate::model::{
    format_hms, format_ms_countdown, ActiveSession, AppConfig, BreakKind, Corporation, Cue,
    PendingBreak, SessionPhase, SessionRecord, TickEvent,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Start,
    Resume,
    Request(BreakKind),
    CancelWait,
    SkipWait,
    Acknowledge,
    EndBreak,
    Interrupt,
    Return,
    Stop,
    CopyReport,
    Select(Corporation),
    Settings,
    TogglePin,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Alert(Cue),
    Silence,
    Save,
    Copy(String),
    OpenSettings,
    TogglePin,
}

impl From<Option<TickEvent>> for Effect {
    fn from(event: Option<TickEvent>) -> Self {
        match event {
            Some(TickEvent::BreakReadyToAck { .. }) => Self::Alert(Cue::Start),
            Some(TickEvent::BreakDoneToAck) => Self::Alert(Cue::End),
            None => Self::None,
        }
    }
}

#[derive(Default)]
pub struct Controller {
    pub config: AppConfig,
    pub active_session: Option<ActiveSession>,
    pub last_session: Option<SessionRecord>,
}

impl Controller {
    pub fn phase(&self) -> SessionPhase {
        self.active_session
            .as_ref()
            .map_or(SessionPhase::Idle, |s| s.phase)
    }

    pub fn report(&self) -> Option<&SessionRecord> {
        self.active_session
            .as_ref()
            .map(|s| &s.record)
            .or(self.last_session.as_ref())
    }

    pub fn pending_alert(&self) -> Option<Cue> {
        match self.phase() {
            SessionPhase::BreakReady => Some(Cue::Start),
            SessionPhase::BreakDone => Some(Cue::End),
            _ => None,
        }
    }

    /// The ordered set of timer buttons for this phase. A stale click can never
    /// replace a running session or bypass an acknowledgement.
    pub fn controls(&self) -> &'static [Action] {
        use Action::*;
        match self.phase() {
            SessionPhase::Idle if self.last_session.is_some() => &[Resume, Start],
            SessionPhase::Idle => &[Start],
            SessionPhase::Work => &[
                Request(BreakKind::Short),
                Request(BreakKind::Long),
                Interrupt,
                Stop,
            ],
            SessionPhase::Waiting => &[SkipWait, CancelWait, Interrupt, Stop],
            SessionPhase::BreakReady | SessionPhase::BreakDone => &[Acknowledge],
            SessionPhase::Break => &[EndBreak, Interrupt, Stop],
            SessionPhase::Interrupted => &[Return, Stop],
        }
    }

    pub fn timer(&self, now_ms: i64) -> String {
        let Some(s) = &self.active_session else {
            return format_hms(0);
        };
        match (s.phase, &s.pending_break) {
            (SessionPhase::Waiting | SessionPhase::Break, Some(pb)) => {
                format_ms_countdown(pb.phase_end_ms - now_ms)
            }
            (SessionPhase::BreakReady | SessionPhase::BreakDone, _) => "00:00".into(),
            (SessionPhase::Interrupted, _) => {
                format_hms(now_ms - s.interrupt_start_ms.unwrap_or(now_ms))
            }
            _ => format_hms(s.record.tracked_ms(now_ms)),
        }
    }

    /// Acknowledgement screens retain the request, but have no running clock.
    pub fn countdown(&self) -> Option<&PendingBreak> {
        let s = self.active_session.as_ref()?;
        if !matches!(s.phase, SessionPhase::Waiting | SessionPhase::Break) {
            return None;
        }
        s.pending_break.as_ref()
    }

    pub fn progress(&self, now_ms: i64) -> Option<f32> {
        let pb = self.countdown()?;
        let span = (pb.phase_end_ms - pb.phase_start_ms).max(1);
        Some(((now_ms - pb.phase_start_ms) as f32 / span as f32).clamp(0.0, 1.0))
    }

    pub fn tick(&mut self, now_ms: i64) -> Effect {
        self.active_session
            .as_mut()
            .and_then(|s| s.tick(now_ms))
            .into()
    }

    pub fn dispatch(&mut self, action: Action, now_ms: i64) -> Effect {
        use Action::*;
        let controls = self.controls();
        match (action, &mut self.active_session) {
            (TogglePin, _) => return Effect::TogglePin,
            (Settings, _) => return Effect::OpenSettings,
            (CopyReport, _) => {
                return self
                    .report()
                    .map_or(Effect::None, |s| Effect::Copy(s.clipboard_report(now_ms)))
            }
            (Select(c), _) => {
                if self.config.ruthless.corporation != c {
                    self.config.ruthless.corporation = c;
                    return Effect::Save;
                }
            }
            _ if !controls.contains(&action) => return Effect::None,
            (Start, slot) => *slot = Some(ActiveSession::start(now_ms)),
            (Resume, slot) => {
                // A settings save while running must retain the last completed
                // report on disk until finish() replaces it.
                *slot = self
                    .last_session
                    .clone()
                    .map(|s| ActiveSession::resume(s, now_ms));
            }
            (Stop, _) => return self.finish(now_ms),
            (Request(kind), Some(s)) => return s.request_break(kind, &self.config, now_ms).into(),
            (CancelWait, Some(s)) => s.cancel_wait(now_ms),
            (SkipWait, Some(s)) => s.skip_wait(now_ms),
            (EndBreak, Some(s)) => s.end_break_early(now_ms),
            (Acknowledge, Some(s)) => {
                s.acknowledge(now_ms);
                return Effect::Silence;
            }
            (Interrupt, Some(s)) => s.start_interrupt(now_ms),
            (Return, Some(s)) => s.end_interrupt(now_ms),
            (_, None) => {}
        }
        Effect::None
    }

    // Exiting the application must also save an unacknowledged session.
    pub fn finish(&mut self, now_ms: i64) -> Effect {
        if let Some(s) = self.active_session.take() {
            self.last_session = Some(s.finish(now_ms));
            Effect::Save
        } else {
            Effect::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, *};
    use crate::model::{GameSound, SoundChoice, ThemeFamily};

    #[test]
    fn queued_break_alerts_are_one_shot_and_require_confirmation() {
        let mut c = Controller::default();
        c.dispatch(Start, 0);
        c.dispatch(Request(BreakKind::Short), 60_000);
        assert_eq!(c.timer(120_000), "02:00");
        assert_eq!(c.tick(240_000), Effect::Alert(Cue::Start));
        assert_eq!(c.tick(242_000), Effect::None);
        assert_eq!(c.pending_alert(), Some(Cue::Start));
        assert_eq!(c.controls(), &[Acknowledge]);
        for stale in [Stop, Start, Resume, Interrupt, SkipWait, EndBreak] {
            assert_eq!(c.dispatch(stale, 242_000), Effect::None);
            assert_eq!(c.phase(), SessionPhase::BreakReady);
        }
        assert_eq!(c.dispatch(Acknowledge, 243_000), Effect::Silence);
        assert_eq!(c.pending_alert(), None);
        assert_eq!(c.timer(243_000), "05:00");
        assert_eq!(c.tick(543_000), Effect::Alert(Cue::End));
        assert_eq!(c.pending_alert(), Some(Cue::End));
        assert_eq!(c.dispatch(Acknowledge, 547_000), Effect::Silence);
        assert_eq!(c.phase(), SessionPhase::Work);
        assert_eq!(c.dispatch(Stop, 548_000), Effect::Save);
        assert_eq!(c.finish(550_000), Effect::None);
        assert_eq!(c.controls(), &[Resume, Start]);
    }

    #[test]
    fn changing_corporation_keeps_the_timer_and_last_finished_session() {
        let mut c = Controller::default();
        c.dispatch(Start, 0);
        c.dispatch(Stop, 20_000);
        c.dispatch(Resume, 200_000);
        c.dispatch(Request(BreakKind::Long), 240_000);
        c.config.family = ThemeFamily::Ruthless;
        for corp in Corporation::ALL {
            let previous = c.config.ruthless.corporation;
            let effect = c.dispatch(Select(corp), 240_000);
            assert_eq!(
                effect,
                if previous == corp {
                    Effect::None
                } else {
                    Effect::Save
                }
            );
            assert_eq!(
                c.config.alert(Cue::Start),
                SoundChoice::Game(GameSound::Signature(corp))
            );
            assert_eq!(
                c.config.alert(Cue::End),
                SoundChoice::Game(GameSound::Warning(corp))
            );
            assert_eq!(c.phase(), SessionPhase::Waiting);
            assert_eq!(c.timer(240_000), "15:00");
            assert_eq!(c.last_session.as_ref().unwrap().tracked_ms(240_000), 20_000);
        }
        c.dispatch(CancelWait, 241_000);
        assert_eq!(c.timer(241_000), "00:01:01");
        assert!(
            matches!(c.dispatch(CopyReport,241_000), Effect::Copy(text) if text.contains("00:01:01"))
        );
        c.dispatch(Stop, 242_000);
        assert_eq!(c.report().unwrap().tracked_ms(242_000), 62_000);
    }

    #[test]
    fn interruptions_preserve_elapsed_progress_and_fractional_seconds() {
        let mut c = Controller::default();
        c.dispatch(Start, 0);
        c.dispatch(Request(BreakKind::Short), 0);
        for (at, phase) in [
            (90_000, SessionPhase::Waiting),
            (179_923, SessionPhase::Break),
        ] {
            let before = c.progress(at).unwrap();
            let timer = c.timer(at);
            c.dispatch(Interrupt, at);
            assert_eq!(c.phase(), SessionPhase::Interrupted);
            assert_eq!(c.progress(at), None);
            assert_eq!(c.timer(at + 5_000), "00:00:05");
            c.dispatch(Return, at + 5_000);
            assert_eq!(c.phase(), phase);
            assert_eq!(c.progress(at + 5_000), Some(before));
            assert_eq!(c.timer(at + 5_000), timer);
            if phase == SessionPhase::Waiting {
                c.dispatch(SkipWait, at + 5_000);
            }
        }
        c.dispatch(EndBreak, 185_000);
        assert_eq!(c.phase(), SessionPhase::Work);
        assert_eq!(c.report().unwrap().compute_stats(185_000).breaks_taken, 1);
        c.dispatch(Request(BreakKind::Short), 185_000);
        c.dispatch(Interrupt, 364_923);
        c.dispatch(Return, 370_000);
        assert_eq!(c.tick(370_076), Effect::None);
        assert_eq!(c.tick(370_077), Effect::Alert(Cue::Start));
    }

    #[test]
    fn zero_wait_alerts_immediately_and_can_be_saved_on_exit() {
        let mut c = Controller::default();
        c.config.short_wait_min = 0.;
        assert_eq!(c.dispatch(Resume, 0), Effect::None);
        assert_eq!(c.controls(), &[Start]);
        c.dispatch(Start, 0);
        assert_eq!(
            c.dispatch(Request(BreakKind::Short), 2000),
            Effect::Alert(Cue::Start)
        );
        assert_eq!(c.finish(2020), Effect::Save);
        assert_eq!(c.report().unwrap().ended_at_ms, Some(2020));
    }
}

use crate::controller::Controller;
use crate::model::{AppConfig, ClickKind, CustomClip, SoundChoice};
#[cfg(feature = "audio")]
use crate::{
    game_audio,
    model::{ClickSet, CyberSound, GameSound, SessionPhase, TickSound},
};
#[cfg(feature = "audio")]
use rodio::{buffer::SamplesBuffer, source::from_iter, Decoder, Source};
#[cfg(feature = "audio")]
use std::{
    fs::File,
    io::Cursor,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

#[cfg(feature = "audio")]
mod worker;

pub struct AudioEngine {
    #[cfg(feature = "audio")]
    tx: mpsc::Sender<AudioCmd>,
    #[cfg(feature = "audio")]
    ticking: Option<Ticking>,
    #[cfg(feature = "audio")]
    tick_preview_until: Option<Instant>,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(feature = "audio"))]
impl AudioEngine {
    pub fn new() -> Self {
        Self {}
    }
    pub fn play(&self, _: &SoundChoice, _: &[CustomClip], _: f32) {}
    pub fn stop_preview(&self) {}
    pub fn start_loop(&self, _: &SoundChoice, _: &[CustomClip], _: f32) {}
    pub fn stop_loop(&self) {}
    pub fn click(&self, _: &AppConfig, _: ClickKind) {}
    pub fn preview_clicks(&self, _: &AppConfig) {}
    pub fn preview_ticks(&mut self, _: &AppConfig) {}
    pub fn sync_ticks(&mut self, _: &Controller, _: i64) {}
}

#[cfg(feature = "audio")]
const TICK_PREVIEW: Duration = Duration::from_millis(2_250);

/// Use the audio sample clock between changes of state. The origin stays fixed
/// across repaints, window resizes and pinning, even if the UI is throttled.
#[cfg(feature = "audio")]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ticking {
    sound: TickSound,
    volume: f32,
    origin_ms: i64,
    until_ms: Option<i64>,
}

#[cfg(feature = "audio")]
impl Ticking {
    fn for_session(state: &Controller, now_ms: i64) -> Option<Self> {
        let (sound, volume) = state.config.tick_playback()?;
        let session = state.active_session.as_ref()?;
        let (origin_ms, until_ms) = match session.phase {
            SessionPhase::Work => (now_ms - session.record.tracked_ms(now_ms), None),
            SessionPhase::Waiting => {
                // The countdown rounds up and may resume with a partial second.
                let end = session.pending_break.as_ref()?.phase_end_ms;
                if end <= now_ms {
                    return None;
                }
                (end, Some(end))
            }
            _ => return None,
        };
        Some(Self {
            sound,
            volume,
            origin_ms,
            until_ms,
        })
    }

    fn source(self, now_ms: i64) -> Option<Box<dyn Source + Send>> {
        let delay_ms = 1_000 - (now_ms - self.origin_ms).rem_euclid(1_000);
        if self.until_ms.is_some_and(|end| end - now_ms <= delay_ms) {
            return None;
        }
        let cycle = recording(game_audio::ticking(self.sound)?, 0)?
            .repeat_infinite()
            .delay(Duration::from_millis(delay_ms as u64));
        // Do not sound the zero digit, even if the window is minimised and
        // the host hasn't had a chance to start the break alert yet.
        Some(match self.until_ms {
            Some(end) => {
                Box::new(cycle.take_duration(Duration::from_millis((end - now_ms) as u64)))
            }
            None => Box::new(cycle),
        })
    }
}

#[cfg(feature = "audio")]
enum Clip {
    Cyber(CyberSound),
    Game(GameSound),
    File(PathBuf),
    CyberClick(ClickKind),
    CyberClickPreview,
    RuthlessClick,
    TickPreview(TickSound),
}

/// Decode on the audio worker. Appending whole silent frames keeps both channels
/// aligned when a stereo recording repeats. The asset itself is one clean take.
#[cfg(feature = "audio")]
fn recording(bytes: &'static [u8], gap_ms: usize) -> Option<SamplesBuffer> {
    let decoder = Decoder::new(Cursor::new(bytes)).ok()?;
    let (channels, rate) = (decoder.channels(), decoder.sample_rate());
    let mut samples: Vec<f32> = decoder.collect();
    let gap_frames = rate.get() as usize * gap_ms / 1000;
    samples.resize(samples.len() + gap_frames * channels.get() as usize, 0.);
    Some(SamplesBuffer::new(channels, rate, samples))
}

#[cfg(feature = "audio")]
impl Clip {
    const FALLBACK: Self = Self::Cyber(CyberSound::IncomingCall);

    fn resolve(choice: &SoundChoice, custom_clips: &[CustomClip]) -> Option<Self> {
        match choice {
            SoundChoice::Muted | SoundChoice::FollowTheme => None,
            SoundChoice::Cyber(sound) => Some(Self::Cyber(*sound)),
            SoundChoice::Game(sound) => Some(Self::Game(*sound)),
            SoundChoice::Custom(id) => Some(
                custom_clips
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|clip| Self::File(clip.file_path.clone()))
                    .unwrap_or(Self::FALLBACK),
            ),
        }
    }

    // A preview and an actual button press use the same set and gain.
    fn button(config: &AppConfig, kind: Option<ClickKind>) -> Option<(Self, f32)> {
        let volume = config.volume().min(1.);
        if volume <= 0.001 {
            return None;
        }
        match config.click_set() {
            ClickSet::Muted => None,
            // The original eight-bit mouse-up sample peaks near full scale.
            ClickSet::Ruthless => Some((Self::RuthlessClick, volume * 0.4)),
            ClickSet::Cyberpunk => Some((
                kind.map_or(Self::CyberClickPreview, Self::CyberClick),
                volume,
            )),
        }
    }

    // Keep an alarm audible even if an imported file has moved or can't decode.
    // Muted choices never create a Clip.
    fn alarm(&self) -> Option<Box<dyn Source + Send>> {
        self.source(true).or_else(|| Self::FALLBACK.source(true))
    }

    fn source(&self, looping: bool) -> Option<Box<dyn Source + Send>> {
        let cycle: Box<dyn Source + Send> = match self {
            Self::Game(sound) => Box::new(recording(
                game_audio::ruthless(*sound),
                if looping { 850 } else { 0 },
            )?),
            Self::Cyber(sound) => Box::new(recording(
                game_audio::cyberpunk(*sound),
                if looping { 1_250 } else { 0 },
            )?),
            // File's TryFrom supplies the byte length and seek support needed
            // by M4A containers whose index may be at the end of the file.
            Self::File(path) => Box::new(Decoder::try_from(File::open(path).ok()?).ok()?),
            Self::RuthlessClick => Box::new(recording(game_audio::RUTHLESS_CLICK, 0)?),
            Self::TickPreview(sound) => Box::new(
                recording(game_audio::ticking(*sound)?, 0)?
                    .repeat_infinite()
                    .take_duration(TICK_PREVIEW),
            ),
            Self::CyberClick(kind) => Box::new(recording(game_audio::cyber_click(*kind), 0)?),
            Self::CyberClickPreview => {
                use ClickKind::*;
                Box::new(from_iter([
                    recording(game_audio::cyber_click(Select), 300)?,
                    recording(game_audio::cyber_click(Confirm), 300)?,
                    recording(game_audio::cyber_click(Back), 0)?,
                ]))
            }
        };
        if looping {
            Some(Box::new(cycle.repeat_infinite()))
        } else {
            Some(cycle)
        }
    }
}

#[cfg(feature = "audio")]
enum AudioCmd {
    Preview(Clip, f32),
    StopPreview,
    Alarm(Clip, f32),
    StopLoop,
    Click(Clip, f32),
    Ticks(Option<Ticking>),
}

#[cfg(feature = "audio")]
impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || worker::run(rx));
        Self::with_sender(tx)
    }

    fn with_sender(tx: mpsc::Sender<AudioCmd>) -> Self {
        Self {
            tx,
            ticking: None,
            tick_preview_until: None,
        }
    }

    pub fn play(&mut self, choice: &SoundChoice, custom_clips: &[CustomClip], volume: f32) {
        self.tick_preview_until = None;
        if let Some(clip) = Clip::resolve(choice, custom_clips).filter(|_| volume > 0.001) {
            let _ = self.tx.send(AudioCmd::Preview(clip, volume.min(1.0)));
        } else {
            self.stop_preview();
        }
    }

    pub fn stop_preview(&mut self) {
        self.tick_preview_until = None;
        let _ = self.tx.send(AudioCmd::StopPreview);
    }

    pub fn preview_ticks(&mut self, config: &AppConfig) {
        if let Some((sound, gain)) = config.tick_playback() {
            self.set_ticks(None);
            self.tick_preview_until = Some(Instant::now() + TICK_PREVIEW);
            let _ = self
                .tx
                .send(AudioCmd::Preview(Clip::TickPreview(sound), gain));
        } else {
            self.stop_preview();
        }
    }

    pub fn sync_ticks(&mut self, state: &Controller, now_ms: i64) {
        if self
            .tick_preview_until
            .is_some_and(|end| Instant::now() < end)
        {
            return;
        }
        self.tick_preview_until = None;
        self.set_ticks(Ticking::for_session(state, now_ms));
    }

    fn set_ticks(&mut self, next: Option<Ticking>) {
        if self.ticking != next {
            self.ticking = next;
            let _ = self.tx.send(AudioCmd::Ticks(next));
        }
    }

    /// Loop until acknowledged. Muting or zeroing volume stops an active loop.
    pub fn start_loop(&mut self, choice: &SoundChoice, custom_clips: &[CustomClip], volume: f32) {
        self.set_ticks(None);
        if self.tick_preview_until.is_some() {
            self.stop_preview();
        }
        if let Some(clip) = Clip::resolve(choice, custom_clips).filter(|_| volume > 0.001) {
            let _ = self.tx.send(AudioCmd::Alarm(clip, volume.min(1.0)));
        } else {
            self.stop_loop();
        }
    }

    pub fn stop_loop(&self) {
        let _ = self.tx.send(AudioCmd::StopLoop);
    }

    pub fn click(&self, config: &AppConfig, kind: ClickKind) {
        if let Some((clip, gain)) = Clip::button(config, Some(kind)) {
            let _ = self.tx.send(AudioCmd::Click(clip, gain));
        }
    }

    pub fn preview_clicks(&mut self, config: &AppConfig) {
        self.tick_preview_until = None;
        if let Some((clip, gain)) = Clip::button(config, None) {
            let _ = self.tx.send(AudioCmd::Preview(clip, gain));
        } else {
            self.stop_preview();
        }
    }
}

#[cfg(all(test, feature = "audio"))]
mod tests {
    use super::*;
    use crate::controller::{Action::*, Effect};
    use crate::model::{BreakKind, Corporation, Cue, GameSound::*, ThemeFamily, TickSettings};

    #[test]
    fn clock_cycles_are_quiet_distinct_and_preview_three_strokes() {
        const SECOND: usize = 16_000;
        let mut heard = Vec::new();
        assert!(game_audio::ticking(TickSound::Off).is_none());
        for sound in TickSound::CYBERPUNK.into_iter().chain(TickSound::RUTHLESS) {
            let cycle = recording(game_audio::ticking(sound).unwrap(), 0).unwrap();
            assert_eq!(cycle.channels().get(), 1);
            assert_eq!(cycle.sample_rate().get(), SECOND as u32);
            let cycle: Vec<_> = cycle.collect();
            let alternating = matches!(sound, TickSound::WallClock | TickSound::Clockwork);
            assert_eq!(cycle.len(), SECOND * if alternating { 2 } else { 1 });
            for beat in cycle.chunks(SECOND) {
                assert_eq!(beat[0], 0.);
                assert!(beat.iter().any(|s| s.abs() > 0.04), "{sound:?}");
                assert!(beat.iter().all(|s| s.abs() < 0.21), "{sound:?}");
                assert!(beat[SECOND / 5..].iter().all(|s| *s == 0.));
                assert!(
                    !heard.iter().any(|prev| prev == beat),
                    "duplicate {sound:?}"
                );
                heard.push(beat.to_vec());
            }
            let preview: Vec<_> = Clip::TickPreview(sound).source(false).unwrap().collect();
            assert!((2 * SECOND + SECOND / 5..3 * SECOND).contains(&preview.len()));
            assert!(preview.iter().eq(cycle.iter().cycle().take(preview.len())));
        }
    }

    #[test]
    fn ticking_aligns_with_digits_and_cannot_run_into_a_break_alert() {
        let mut c = Controller::default();
        c.config.family = ThemeFamily::Cyberpunk;
        c.config.cyberpunk_ticking.sound = TickSound::WallClock;
        c.dispatch(Start, 100);
        let plan = Ticking::for_session(&c, 350).unwrap();
        let mut work = plan.source(350).unwrap();
        let cycle: Vec<_> = recording(game_audio::ticking(plan.sound).unwrap(), 0)
            .unwrap()
            .collect();
        assert!(work.by_ref().take(750 * 16).all(|v| v == 0.));
        assert!(work
            .take(96_000)
            .eq(cycle.iter().copied().cycle().take(96_000)));

        c.dispatch(Request(BreakKind::Short), 800);
        let waiting = Ticking::for_session(&c, 178_350).unwrap();
        assert_eq!(waiting.until_ms, Some(180_800));
        // Two audible beats at 178.8 and 179.8 seconds, even if the UI never wakes.
        let samples: Vec<_> = waiting.source(178_350).unwrap().collect();
        assert!(samples.len().abs_diff(2_450 * 16) <= 1);
        assert!(samples[..450 * 16].iter().all(|v| *v == 0.));
        let beats = &samples[450 * 16..];
        assert_eq!(beats, &cycle[..beats.len()]);
        for now in [179_800, 180_799, 180_800, 180_801] {
            assert!(waiting.source(now).is_none());
        }
        assert!(Ticking::for_session(&c, 180_800).is_none());
    }

    #[test]
    fn ticking_follows_only_work_and_queued_work_through_interruptions() {
        let mut c = Controller::default();
        c.config.ruthless.ticking.sound = TickSound::Circuit;
        c.config.family = ThemeFamily::Ruthless;
        let playing = |c: &Controller, now| Ticking::for_session(c, now).is_some();
        assert!(!playing(&c, 0));
        for (at, action, audible) in [
            (100, Start, true),
            (200, Interrupt, false),
            (500, Return, true),
            (800, Request(BreakKind::Short), true),
            (900, CancelWait, true),
            (1_000, Request(BreakKind::Long), true),
            (1_200, SkipWait, false),
            (1_500, Interrupt, false),
            (2_000, Return, false),
            (2_500, EndBreak, true),
            (2_700, Stop, false),
            (3_000, Resume, true),
            (4_000, Request(BreakKind::Short), true),
            (4_001, Interrupt, false),
            (4_239, Return, true),
        ] {
            c.dispatch(action, at);
            assert_eq!(playing(&c, at), audible, "{action:?}");
        }
        assert_eq!(c.tick(184_238), Effect::Alert(Cue::Start));
        assert!(!playing(&c, 184_238));
        c.dispatch(Acknowledge, 185_000);
        assert!(!playing(&c, 185_000));
        assert_eq!(c.tick(485_000), Effect::Alert(Cue::End));
        assert!(!playing(&c, 485_000));
        c.dispatch(Acknowledge, 486_000);
        assert!(playing(&c, 486_000));
        c.config.short_wait_min = 0.;
        c.dispatch(Request(BreakKind::Short), 487_000);
        assert!(!playing(&c, 487_000));
    }

    #[test]
    fn ticks_use_both_levels_and_never_stack_on_repaints_or_preview() {
        let (tx, rx) = mpsc::channel();
        let mut audio = AudioEngine::with_sender(tx);
        let mut c = Controller::default();
        c.config.family = ThemeFamily::Cyberpunk;
        c.dispatch(Start, 0);
        audio.sync_ticks(&c, 0);
        assert!(rx.try_recv().is_err());
        c.config.cyberpunk_ticking.sound = TickSound::Techno;
        for at in [200, 201, 999, 1000, 1001, 7000] {
            audio.sync_ticks(&c, at);
        }
        let plan = Ticking::for_session(&c, 7_000).unwrap();
        assert_eq!(plan.volume, 0.2);
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::Ticks(Some(p))) if p == plan));
        assert!(rx.try_recv().is_err());
        let mut draft = c.config.clone();
        draft.cyberpunk_ticking = TickSettings {
            sound: TickSound::Brass,
            volume: 0.5,
        };
        audio.preview_ticks(&draft);
        audio.sync_ticks(&c, 7_001);
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::Ticks(None))));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Preview(Clip::TickPreview(TickSound::Brass), 0.4))
        ));
        assert!(rx.try_recv().is_err());
        audio.stop_preview();
        audio.sync_ticks(&c, 7_100);
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::StopPreview)));
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::Ticks(Some(p))) if p == plan));
        c.config = draft;
        audio.sync_ticks(&c, 7_200);
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Ticks(Some(Ticking {
                sound: TickSound::Brass,
                volume: 0.4,
                ..
            })))
        ));
        c.config.volume = 0.;
        audio.sync_ticks(&c, 7_300);
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::Ticks(None))));
        c.config.volume = 1.;
        c.config.cyberpunk_ticking.volume = 0.;
        audio.sync_ticks(&c, 7_400);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn finishing_a_preview_restores_the_live_clock_and_an_alert_silences_both() {
        let (tx, rx) = mpsc::channel();
        let mut audio = AudioEngine::with_sender(tx);
        let mut c = Controller::default();
        c.config.family = ThemeFamily::Cyberpunk;
        c.config.cyberpunk_ticking.sound = TickSound::WallClock;
        c.dispatch(Start, 0);
        audio.preview_ticks(&c.config);
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Preview(Clip::TickPreview(_), _))
        ));
        audio.tick_preview_until = Some(Instant::now());
        audio.sync_ticks(&c, 2_251);
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::Ticks(Some(_)))));
        audio.preview_ticks(&c.config);
        audio.start_loop(&SoundChoice::CYBER_START, &[], 1.);
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::Ticks(None))));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Preview(Clip::TickPreview(_), _))
        ));
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::StopPreview)));
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::Alarm(_, _))));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn all_game_alerts_are_distinct_non_silent_stereo_recordings() {
        let sounds = Corporation::ALL
            .into_iter()
            .flat_map(|corp| [Signature(corp), Warning(corp)])
            .chain([Title]);
        let mut recordings = Vec::new();
        for sound in sounds {
            let source = Clip::Game(sound).source(false).unwrap();
            assert_eq!(
                (source.channels().get(), source.sample_rate().get()),
                (2, 22_050)
            );
            let samples: Vec<_> = source.collect();
            assert!(
                (2 * 44_100..8 * 44_100).contains(&samples.len()),
                "{sound:?}"
            );
            assert!(samples.iter().any(|s| s.abs() > 0.09), "{sound:?}");
            assert!(!recordings.contains(&samples), "duplicate {sound:?}");
            recordings.push(samples);
        }
        let click = Clip::RuthlessClick.source(false).unwrap();
        assert_eq!(
            (click.channels().get(), click.sample_rate().get()),
            (1, 22_050)
        );
        let samples: Vec<_> = click.collect();
        assert_eq!(samples.len(), 5_792);
        assert!(samples.iter().any(|s| s.abs() > 0.1));
    }

    #[test]
    fn game_alarm_repeats_preview_with_a_quiet_gap() {
        let clip = || Clip::Game(Signature(Corporation::Clockwork));
        let preview: Vec<_> = clip().source(false).unwrap().collect();
        let mut alarm = clip().source(true).unwrap();
        let pause =
            (alarm.sample_rate().get() as usize * 850 / 1000) * alarm.channels().get() as usize;
        assert!(alarm
            .by_ref()
            .take(preview.len())
            .eq(preview.iter().copied()));
        assert!(alarm
            .by_ref()
            .take(pause)
            .eq(std::iter::repeat_n(0.0, pause)));
        assert!(alarm.take(preview.len()).eq(preview));
    }

    #[test]
    fn custom_file_repeats_without_the_game_pause() {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/ruthless/audio/mouse_up.wav");
        let preview: Vec<_> = Clip::RuthlessClick.source(false).unwrap().collect();
        let alarm = Clip::File(path).source(true).unwrap();
        assert!(alarm
            .take(2 * preview.len())
            .eq(preview.iter().chain(&preview).copied()));
    }

    #[test]
    fn imported_m4a_can_seek_to_its_trailing_index() {
        // A 200 ms, 440 Hz sine tone encoded as AAC with FFmpeg's default
        // MP4 layout. The index follows the audio and requires a known file length.
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.m4a");
        let source = Clip::File(path).source(false).unwrap();
        assert_eq!(
            (source.channels().get(), source.sample_rate().get()),
            (1, 22_050)
        );
        let samples: Vec<_> = source.collect();
        assert!(samples.len() >= 4_000);
        assert!(samples.iter().any(|s| s.abs() > 0.05));
    }

    #[test]
    fn unavailable_custom_alarm_uses_audible_fallback() {
        let alarm = Clip::File(PathBuf::new()).alarm().unwrap();
        assert!(alarm.take(4410).any(|v| v.abs() > 0.05));
    }

    #[test]
    fn click_sets_follow_the_selection_and_use_the_active_volume() {
        let (tx, rx) = mpsc::channel();
        let mut engine = AudioEngine::with_sender(tx);
        let mut c = AppConfig {
            family: ThemeFamily::Cyberpunk,
            volume: 0.25,
            cyberpunk_clicks: ClickSet::Ruthless,
            ..Default::default()
        };
        c.ruthless.volume = 0.5;
        c.ruthless.clicks = ClickSet::Cyberpunk;

        engine.click(&c, ClickKind::Back);
        engine.preview_clicks(&c);
        c.cyberpunk_clicks = ClickSet::Muted;
        engine.click(&c, ClickKind::Confirm);
        engine.start_loop(&c.alert(Cue::Start), &[], c.volume());
        c.family = ThemeFamily::Ruthless;
        engine.click(&c, ClickKind::Confirm);
        engine.preview_clicks(&c);
        c.ruthless.clicks = ClickSet::Muted;
        engine.click(&c, ClickKind::Select);
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Click(Clip::RuthlessClick, 0.1))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Preview(Clip::RuthlessClick, 0.1))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Alarm(Clip::Cyber(CyberSound::IncomingCall), 0.25))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Click(Clip::CyberClick(ClickKind::Confirm), 0.5))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Preview(Clip::CyberClickPreview, 0.5))
        ));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn cyber_click_preview_plays_all_three_short_recordings_in_order() {
        let mut preview = Clip::CyberClickPreview.source(false).unwrap();
        let rate = preview.sample_rate().get() as usize;
        let mut heard = Vec::new();
        for kind in [ClickKind::Select, ClickKind::Confirm, ClickKind::Back] {
            let click = Clip::CyberClick(kind).source(false).unwrap();
            assert_eq!(
                (click.channels().get(), click.sample_rate().get()),
                (1, 16_000)
            );
            let samples: Vec<_> = click.collect();
            assert!((rate / 50..rate / 6).contains(&samples.len()));
            assert!(samples.iter().any(|v| v.abs() > 0.08));
            assert!(samples.iter().all(|v| v.abs() < 0.4));
            assert!(!heard.contains(&samples), "duplicate {kind:?}");
            assert!(preview
                .by_ref()
                .take(samples.len())
                .eq(samples.iter().copied()));
            if kind != ClickKind::Back {
                let gap = rate * 300 / 1_000;
                assert!(preview.by_ref().take(gap).eq(std::iter::repeat_n(0., gap)));
            }
            heard.push(samples);
        }
        assert_eq!(preview.next(), None);
    }

    #[test]
    fn cyber_alarms_repeat_each_complete_recording_after_a_pause() {
        let mut heard = Vec::new();
        for sound in CyberSound::ALL {
            let clip = || Clip::resolve(&SoundChoice::Cyber(sound), &[]).unwrap();
            let preview: Vec<_> = clip().source(false).unwrap().collect();
            let mut alarm = clip().alarm().unwrap();
            assert_eq!(
                (alarm.channels().get(), alarm.sample_rate().get()),
                (1, 16_000)
            );
            assert!((8_000..80_000).contains(&preview.len()), "{sound:?}");
            assert!(preview.iter().any(|s| s.abs() > 0.1), "{sound:?}");
            assert!(preview.iter().all(|s| s.abs() < 0.65), "{sound:?}");
            assert_eq!(preview.first(), Some(&0.));
            assert_eq!(preview.last(), Some(&0.));
            assert!(!heard.contains(&preview), "duplicate {sound:?}");
            let gap = alarm.sample_rate().get() as usize * 1_250 / 1_000;
            assert!(alarm
                .by_ref()
                .take(preview.len())
                .eq(preview.iter().copied()));
            assert!(alarm.by_ref().take(gap).eq(std::iter::repeat_n(0., gap)));
            assert!(alarm.take(preview.len()).eq(preview.iter().copied()));
            heard.push(preview);
        }
    }

    #[test]
    fn clicks_and_previews_do_not_replace_alarm_commands() {
        let (tx, rx) = mpsc::channel();
        let mut engine = AudioEngine::with_sender(tx);
        let choice = SoundChoice::Game(Title);
        engine.start_loop(&choice, &[], 0.75);
        let mut config = AppConfig {
            family: ThemeFamily::Cyberpunk,
            ..Default::default()
        };
        engine.click(&config, ClickKind::Select);
        engine.play(&choice, &[], 1.0);
        engine.stop_preview();
        engine.start_loop(&SoundChoice::Muted, &[], 1.0);
        engine.start_loop(&choice, &[], 0.0);
        config.volume = 0.;
        engine.click(&config, ClickKind::Confirm);
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Alarm(Clip::Game(Title), 0.75))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Click(Clip::CyberClick(ClickKind::Select), 0.8))
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCmd::Preview(Clip::Game(Title), 1.0))
        ));
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::StopPreview)));
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::StopLoop)));
        assert!(matches!(rx.try_recv(), Ok(AudioCmd::StopLoop)));
        assert!(rx.try_recv().is_err());
    }
}

use crate::APP_NAME;
use chrono::{Local, TimeZone};
use serde::{Deserialize, Deserializer, Serialize};
use std::cell::Cell;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClickSet {
    Cyberpunk,
    #[serde(alias = "Boardroom")]
    Ruthless,
    Muted,
}

impl ClickSet {
    pub const ALL: [Self; 3] = [Self::Cyberpunk, Self::Ruthless, Self::Muted];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cyberpunk => "Cyberpunk",
            Self::Ruthless => "Ruthless.com",
            Self::Muted => "Muted",
        }
    }

    // Old checkboxes enabled the owning theme's clicks, even for an inactive theme.
    fn restore<'de, D: Deserializer<'de>>(d: D, enabled: Self) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Set(ClickSet),
            Checkbox(bool),
        }
        Ok(match Saved::deserialize(d)? {
            Saved::Set(set) => set,
            Saved::Checkbox(true) => enabled,
            Saved::Checkbox(false) => Self::Muted,
        })
    }

    fn cyberpunk<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::restore(d, Self::Cyberpunk)
    }

    fn ruthless<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::restore(d, Self::Ruthless)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CyberSound {
    IncomingCall,
    NewMessage,
    Elevator,
    HackComplete,
    NewQuest,
    QuestComplete,
}

impl CyberSound {
    pub const ALL: [Self; 6] = [
        Self::IncomingCall,
        Self::NewMessage,
        Self::Elevator,
        Self::HackComplete,
        Self::NewQuest,
        Self::QuestComplete,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::IncomingCall => "Incoming Call",
            Self::NewMessage => "New Message",
            Self::Elevator => "Elevator Chime",
            Self::HackComplete => "Hack Complete",
            Self::NewQuest => "New Quest",
            Self::QuestComplete => "Quest Complete",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickKind {
    Select,
    Confirm,
    Back,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TickSound {
    WallClock,
    Circuit,
    Pulse,
    Clockwork,
    Techno,
    Brass,
    // An unavailable recording must not invalidate the rest of a saved session.
    #[default]
    #[serde(other)]
    Off,
}

impl TickSound {
    pub const CYBERPUNK: [Self; 3] = [Self::WallClock, Self::Circuit, Self::Pulse];
    pub const RUTHLESS: [Self; 3] = [Self::Clockwork, Self::Techno, Self::Brass];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::WallClock => "Wall clock",
            Self::Circuit => "Circuit tick",
            Self::Pulse => "Digital pulse",
            Self::Clockwork => "Clockwork tick",
            Self::Techno => "Techno tap",
            Self::Brass => "Brass click",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TickSettings {
    pub sound: TickSound,
    /// Fraction of this theme's overall volume.
    pub volume: f32,
}

impl Default for TickSettings {
    fn default() -> Self {
        Self {
            sound: TickSound::Off,
            volume: 0.25,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomClip {
    pub id: String,
    pub name: String,
    pub file_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoundChoice {
    Cyber(CyberSound),
    Custom(String),
    FollowTheme,
    Game(GameSound),
    Muted,
}

impl SoundChoice {
    pub const CYBER_START: Self = Self::Cyber(CyberSound::IncomingCall);
    pub const CYBER_END: Self = Self::Cyber(CyberSound::NewMessage);

    pub fn display_label(&self, custom_clips: &[CustomClip]) -> String {
        match self {
            SoundChoice::Cyber(sound) => sound.label().into(),
            SoundChoice::Custom(id) => custom_clips
                .iter()
                .find(|c| c.id == *id)
                .map(|c| format!("Custom • {}", c.name))
                .unwrap_or_else(|| "Custom Clip (Missing)".to_string()),
            SoundChoice::FollowTheme => "Follow corporation".into(),
            SoundChoice::Game(sound) => sound.label(),
            SoundChoice::Muted => "Muted".to_string(),
        }
    }

    // Resolve retired presets by slot while reading old files. Never expose a
    // removed sound to the player or write it back on the next save.
    fn restore<'de, D: Deserializer<'de>>(d: D, fallback: Self) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Current(SoundChoice),
            Retired {
                #[serde(rename = "Builtin", alias = "Cyber")]
                _name: String,
            },
        }
        Ok(match Saved::deserialize(d)? {
            Saved::Current(Self::FollowTheme) | Saved::Retired { .. } => fallback,
            Saved::Current(choice) => choice,
        })
    }

    fn cyber_start<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::restore(d, Self::CYBER_START)
    }

    fn cyber_end<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::restore(d, Self::CYBER_END)
    }

    fn ruthless<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::restore(d, Self::FollowTheme)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    NightCity,
    ArasakaCrimson,
    NeonSprawl,
    NetrunnerTerminal,
    NeonSamurai,
    DogtownRust,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 6] = [
        ThemePreset::NightCity,
        ThemePreset::ArasakaCrimson,
        ThemePreset::NeonSprawl,
        ThemePreset::NetrunnerTerminal,
        ThemePreset::NeonSamurai,
        ThemePreset::DogtownRust,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::NightCity => "Night City 2077",
            ThemePreset::ArasakaCrimson => "Arasaka Relic",
            ThemePreset::NeonSprawl => "Neon Sprawl",
            ThemePreset::NetrunnerTerminal => "Netrunner Matrix",
            ThemePreset::NeonSamurai => "Neon Samurai",
            ThemePreset::DogtownRust => "Dogtown Amber",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            ThemePreset::NightCity => "NC-77",
            ThemePreset::ArasakaCrimson => "ARA-01",
            ThemePreset::NeonSprawl => "SYN-88",
            ThemePreset::NetrunnerTerminal => "NET-09",
            ThemePreset::NeonSamurai => "SAM-20",
            ThemePreset::DogtownRust => "DOG-05",
        }
    }
}

/// Each family has its own appearance and selections from the shared sound library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeFamily {
    Cyberpunk,
    #[default]
    Ruthless,
}

impl ThemeFamily {
    pub const ALL: [Self; 2] = [Self::Cyberpunk, Self::Ruthless];

    // Saved configurations from before the theme picker were Cyberpunk-only.
    fn legacy() -> Self {
        Self::Cyberpunk
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cyberpunk => "CYBERPUNK",
            Self::Ruthless => "RUTHLESS.COM",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Corporation {
    Clockwork,
    #[default]
    Techno,
    Fire,
    Organic,
    Medieval,
    Industry,
    Evil,
    Startup,
}

impl Corporation {
    pub const ALL: [Self; 8] = [
        Self::Clockwork,
        Self::Techno,
        Self::Fire,
        Self::Organic,
        Self::Medieval,
        Self::Industry,
        Self::Evil,
        Self::Startup,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Clockwork => "Clockwork",
            Self::Techno => "Techno",
            Self::Fire => "Fire",
            Self::Organic => "Organic",
            Self::Medieval => "Medieval",
            Self::Industry => "Industry",
            Self::Evil => "Evil",
            Self::Startup => "Start-up",
        }
    }

    pub fn cycle(self, delta: i32) -> Self {
        let i = Self::ALL
            .iter()
            .position(|&c| c == self)
            .unwrap_or_default() as i32;
        Self::ALL[(i + delta).rem_euclid(Self::ALL.len() as i32) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameSound {
    Signature(Corporation),
    Warning(Corporation),
    Title,
}

impl GameSound {
    pub fn label(self) -> String {
        match self {
            Self::Signature(c) => format!("{} • Signature", c.name()),
            Self::Warning(c) => format!("{} • Warning", c.name()),
            Self::Title => "Main theme".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Start,
    End,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuthlessSettings {
    pub corporation: Corporation,
    pub scanlines: bool,
    pub motion: bool,
    pub news_art: bool,
    /// Elapsed work minutes at which the four successive upgrades appear.
    pub upgrade_minutes: [f64; 4],
    #[serde(deserialize_with = "ClickSet::ruthless")]
    pub clicks: ClickSet,
    pub ticking: TickSettings,
    #[serde(deserialize_with = "SoundChoice::ruthless")]
    pub sound_start: SoundChoice,
    #[serde(deserialize_with = "SoundChoice::ruthless")]
    pub sound_end: SoundChoice,
    pub volume: f32,
}

impl Default for RuthlessSettings {
    fn default() -> Self {
        Self {
            corporation: Corporation::default(),
            scanlines: true,
            motion: true,
            news_art: true,
            upgrade_minutes: [5., 10., 15., 20.],
            clicks: ClickSet::Ruthless,
            ticking: TickSettings::default(),
            sound_start: SoundChoice::FollowTheme,
            sound_end: SoundChoice::FollowTheme,
            volume: 0.65,
        }
    }
}

impl RuthlessSettings {
    pub fn upgrade_ms(&self) -> [i64; 4] {
        self.upgrade_minutes
            .map(|minutes| (minutes * 60_000.).round() as i64)
    }

    /// Keep the schedule chronological without making the user edit the last
    /// milestone first. Only push overlapping neighbours, by a minute when possible.
    pub fn set_upgrade(&mut self, index: usize, minute: f64) {
        if !minute.is_finite() || minute <= 0. {
            return;
        }
        // Work in hundredths so adjacent decimal values stay distinct at both bounds.
        const MINUTE: i32 = 100;
        const MAX: i32 = u16::MAX as i32 * MINUTE;
        let hundredths = |m: f64| (m * f64::from(MINUTE)).round() as i32;
        let mut times = self.upgrade_minutes.map(hundredths);
        let last = times.len() - 1;
        times[index] = hundredths(minute).clamp(index as i32 + 1, MAX - (last - index) as i32);
        for i in (0..index).rev() {
            if times[i] >= times[i + 1] {
                times[i] = (times[i + 1] - MINUTE).max(i as i32 + 1);
            }
        }
        for i in index + 1..times.len() {
            if times[i] <= times[i - 1] {
                times[i] = (times[i - 1] + MINUTE).min(MAX - (last - i) as i32);
            }
        }
        self.upgrade_minutes = times.map(|m| f64::from(m) / f64::from(MINUTE));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[serde(default = "ThemeFamily::legacy")]
    pub family: ThemeFamily,
    pub ruthless: RuthlessSettings,
    pub short_wait_min: f64,
    pub short_break_min: f64,
    pub long_wait_min: f64,
    pub long_break_min: f64,
    #[serde(deserialize_with = "SoundChoice::cyber_start")]
    pub sound_start: SoundChoice,
    #[serde(deserialize_with = "SoundChoice::cyber_end")]
    pub sound_end: SoundChoice,
    pub volume: f32,
    #[serde(deserialize_with = "ClickSet::cyberpunk")]
    pub cyberpunk_clicks: ClickSet,
    pub cyberpunk_ticking: TickSettings,
    pub custom_clips: Vec<CustomClip>,
    pub theme: ThemePreset,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            family: ThemeFamily::default(),
            ruthless: RuthlessSettings::default(),
            short_wait_min: 3.0,
            short_break_min: 5.0,
            long_wait_min: 15.0,
            long_break_min: 30.0,
            sound_start: SoundChoice::CYBER_START,
            sound_end: SoundChoice::CYBER_END,
            volume: 0.8,
            cyberpunk_clicks: ClickSet::Cyberpunk,
            cyberpunk_ticking: TickSettings::default(),
            custom_clips: Vec::new(),
            theme: ThemePreset::NightCity,
        }
    }
}

impl AppConfig {
    /// Switching into Ruthless.com starts with its default corporation. Loading
    /// saved settings or reopening the active tab keeps the user's choice.
    pub fn select_family(&mut self, family: ThemeFamily) {
        if family == ThemeFamily::Ruthless && self.family != family {
            self.ruthless.corporation = Corporation::default();
        }
        self.family = family;
    }

    pub fn ticking(&self) -> TickSettings {
        match self.family {
            ThemeFamily::Cyberpunk => self.cyberpunk_ticking,
            ThemeFamily::Ruthless => self.ruthless.ticking,
        }
    }

    /// The picker, preview and live clock share the same mute and gain rules.
    pub fn tick_playback(&self) -> Option<(TickSound, f32)> {
        let tick = self.ticking();
        let gain = tick.volume.clamp(0., 1.) * self.volume().clamp(0., 1.);
        (tick.sound != TickSound::Off && gain > 0.).then_some((tick.sound, gain))
    }

    pub fn click_set(&self) -> ClickSet {
        match self.family {
            ThemeFamily::Cyberpunk => self.cyberpunk_clicks,
            ThemeFamily::Ruthless => self.ruthless.clicks,
        }
    }

    pub fn volume(&self) -> f32 {
        match self.family {
            ThemeFamily::Cyberpunk => self.volume,
            ThemeFamily::Ruthless => self.ruthless.volume,
        }
    }

    pub fn alert(&self, cue: Cue) -> SoundChoice {
        let selected = match (self.family, cue) {
            (ThemeFamily::Cyberpunk, Cue::Start) => &self.sound_start,
            (ThemeFamily::Cyberpunk, Cue::End) => &self.sound_end,
            (ThemeFamily::Ruthless, Cue::Start) => &self.ruthless.sound_start,
            (ThemeFamily::Ruthless, Cue::End) => &self.ruthless.sound_end,
        };
        if self.family == ThemeFamily::Ruthless && *selected == SoundChoice::FollowTheme {
            SoundChoice::Game(match cue {
                Cue::Start => GameSound::Signature(self.ruthless.corporation),
                Cue::End => GameSound::Warning(self.ruthless.corporation),
            })
        } else {
            selected.clone()
        }
    }

    /// The library is shared, so removing a clip must repair even an inactive family's alerts.
    pub fn forget_clip(&mut self, id: &str) {
        let removed = SoundChoice::Custom(id.into());
        self.custom_clips.retain(|c| c.id != id);
        for (slot, fallback) in [
            (&mut self.sound_start, SoundChoice::CYBER_START),
            (&mut self.sound_end, SoundChoice::CYBER_END),
            (&mut self.ruthless.sound_start, SoundChoice::FollowTheme),
            (&mut self.ruthless.sound_end, SoundChoice::FollowTheme),
        ] {
            if *slot == removed {
                *slot = fallback;
            }
        }
    }

    /// Reset the selected family and shared timer values. Keep the library and the other family.
    pub fn reset_selected(&mut self) {
        let defaults = Self::default();
        self.short_wait_min = defaults.short_wait_min;
        self.short_break_min = defaults.short_break_min;
        self.long_wait_min = defaults.long_wait_min;
        self.long_break_min = defaults.long_break_min;
        match self.family {
            ThemeFamily::Cyberpunk => {
                self.theme = defaults.theme;
                self.sound_start = defaults.sound_start;
                self.sound_end = defaults.sound_end;
                self.volume = defaults.volume;
                self.cyberpunk_clicks = defaults.cyberpunk_clicks;
                self.cyberpunk_ticking = defaults.cyberpunk_ticking;
            }
            ThemeFamily::Ruthless => self.ruthless = defaults.ruthless,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SegmentKind {
    Work,
    Wait,
    Break,
    Interrupt,
    BreakInterrupt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    pub kind: SegmentKind,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    segments: Vec<Segment>,
    // Closed segments are append-only. Never persist derived data or cache
    // the live segment, whose duration still depends on the sample time.
    #[serde(skip)]
    closed: Cell<SegmentTotals>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BreakKind {
    Short,
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPhase {
    Idle,
    Work,
    Waiting,
    BreakReady,
    Break,
    BreakDone,
    Interrupted,
}

#[derive(Debug, Clone)]
pub struct PendingBreak {
    pub kind: BreakKind,
    pub break_ms: i64,
    pub phase_start_ms: i64,
    pub phase_end_ms: i64,
}

#[derive(Debug, Clone)]
pub enum InterruptedReturn {
    Work,
    Waiting(PendingBreak),
    Break(PendingBreak),
}

#[derive(Debug, Clone)]
pub struct ActiveSession {
    pub record: SessionRecord,
    pub phase: SessionPhase,
    pub pending_break: Option<PendingBreak>,
    pub interrupt_start_ms: Option<i64>,
    pub interrupt_return: Option<InterruptedReturn>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickEvent {
    BreakReadyToAck { break_ms: i64 },
    BreakDoneToAck,
}

impl ActiveSession {
    pub fn start(now_ms: i64) -> Self {
        Self {
            record: SessionRecord {
                started_at_ms: now_ms,
                ended_at_ms: None,
                closed: Cell::default(),
                segments: vec![Segment {
                    kind: SegmentKind::Work,
                    start_ms: now_ms,
                    end_ms: None,
                }],
            },
            phase: SessionPhase::Work,
            pending_break: None,
            interrupt_start_ms: None,
            interrupt_return: None,
        }
    }

    /// Resumes a previously finished session by reopening it with a new Work
    /// segment at `now_ms`. Any time elapsed while stopped is excluded from
    /// tracked totals and chart duration.
    pub fn resume(mut record: SessionRecord, now_ms: i64) -> Self {
        let fallback_end = record.ended_at_ms.unwrap_or(now_ms);
        if let Some(last) = record.segments.last_mut() {
            if last.end_ms.is_none() {
                last.end_ms = Some(fallback_end);
            }
        }
        record.ended_at_ms = None;
        record.segments.push(Segment {
            kind: SegmentKind::Work,
            start_ms: now_ms,
            end_ms: None,
        });
        Self {
            record,
            phase: SessionPhase::Work,
            pending_break: None,
            interrupt_start_ms: None,
            interrupt_return: None,
        }
    }

    fn push_segment(&mut self, kind: SegmentKind, now_ms: i64) {
        if let Some(last) = self.record.segments.last_mut() {
            if last.end_ms.is_none() {
                last.end_ms = Some(now_ms);
            }
        }
        self.record.segments.push(Segment {
            kind,
            start_ms: now_ms,
            end_ms: None,
        });
    }

    pub fn request_break(
        &mut self,
        kind: BreakKind,
        config: &AppConfig,
        now_ms: i64,
    ) -> Option<TickEvent> {
        if self.phase != SessionPhase::Work {
            return None;
        }
        let (wait_min, break_min) = match kind {
            BreakKind::Short => (config.short_wait_min, config.short_break_min),
            BreakKind::Long => (config.long_wait_min, config.long_break_min),
        };
        let wait_ms = (wait_min.max(0.0) * 60_000.0).round() as i64;
        let break_ms = (break_min.max(0.01) * 60_000.0).round().max(1_000.0) as i64;

        if wait_ms <= 0 {
            self.phase = SessionPhase::BreakReady;
            self.pending_break = Some(PendingBreak {
                kind,
                break_ms,
                phase_start_ms: now_ms,
                phase_end_ms: now_ms,
            });
            return Some(TickEvent::BreakReadyToAck { break_ms });
        }

        self.phase = SessionPhase::Waiting;
        self.pending_break = Some(PendingBreak {
            kind,
            break_ms,
            phase_start_ms: now_ms,
            phase_end_ms: now_ms + wait_ms,
        });
        self.push_segment(SegmentKind::Wait, now_ms);
        None
    }

    /// Acknowledges a pending BreakReady or BreakDone alert, transitioning into
    /// Break or Work respectively. Returns true if a transition occurred.
    pub fn acknowledge(&mut self, now_ms: i64) -> bool {
        match (self.phase, self.pending_break.clone()) {
            (SessionPhase::BreakReady, Some(pb)) => {
                self.phase = SessionPhase::Break;
                self.pending_break = Some(PendingBreak {
                    kind: pb.kind,
                    break_ms: pb.break_ms,
                    phase_start_ms: now_ms,
                    phase_end_ms: now_ms + pb.break_ms,
                });
                self.push_segment(SegmentKind::Break, now_ms);
                true
            }
            (SessionPhase::BreakDone, _) => {
                self.phase = SessionPhase::Work;
                self.pending_break = None;
                self.push_segment(SegmentKind::Work, now_ms);
                true
            }
            _ => false,
        }
    }

    /// Suspend an active timer. An alert must be acknowledged before interrupting.
    pub fn start_interrupt(&mut self, now_ms: i64) {
        let (ret, kind) = match self.phase {
            SessionPhase::Work => (InterruptedReturn::Work, SegmentKind::Interrupt),
            SessionPhase::Waiting | SessionPhase::Break => {
                let Some(pb) = self.pending_break.take() else {
                    return;
                };
                if self.phase == SessionPhase::Waiting {
                    (InterruptedReturn::Waiting(pb), SegmentKind::Interrupt)
                } else {
                    (InterruptedReturn::Break(pb), SegmentKind::BreakInterrupt)
                }
            }
            _ => return,
        };
        self.phase = SessionPhase::Interrupted;
        self.interrupt_start_ms = Some(now_ms);
        self.interrupt_return = Some(ret);
        self.push_segment(kind, now_ms);
    }

    pub fn end_interrupt(&mut self, now_ms: i64) {
        if self.phase != SessionPhase::Interrupted {
            return;
        }
        let paused_ms = (now_ms - self.interrupt_start_ms.take().unwrap_or(now_ms)).max(0);
        let (phase, kind, pending) = match self.interrupt_return.take() {
            Some(InterruptedReturn::Break(pb)) => {
                (SessionPhase::Break, SegmentKind::Break, Some(pb))
            }
            Some(InterruptedReturn::Waiting(pb)) => {
                (SessionPhase::Waiting, SegmentKind::Wait, Some(pb))
            }
            _ => (SessionPhase::Work, SegmentKind::Work, None),
        };
        self.phase = phase;
        // Shift both boundaries so elapsed progress and the precise remaining
        // time survive interruptions, even during the timer's final second.
        self.pending_break = pending.map(|mut pb| {
            pb.phase_start_ms += paused_ms;
            pb.phase_end_ms += paused_ms;
            pb
        });
        self.push_segment(kind, now_ms);
    }

    pub fn resume_from_interrupt_label(&self) -> &'static str {
        match self.interrupt_return {
            Some(InterruptedReturn::Break(_)) => "RESUME BREAK",
            Some(InterruptedReturn::Waiting(_)) => "RESUME WAIT",
            _ => "RESUME WORK",
        }
    }

    pub fn cancel_wait(&mut self, now_ms: i64) {
        if self.phase != SessionPhase::Waiting {
            return;
        }
        self.phase = SessionPhase::Work;
        self.pending_break = None;
        self.push_segment(SegmentKind::Work, now_ms);
    }

    /// Skips the remaining wait period and immediately begins the requested break.
    pub fn skip_wait(&mut self, now_ms: i64) {
        if self.phase != SessionPhase::Waiting {
            return;
        }
        if let Some(pb) = self.pending_break.clone() {
            self.phase = SessionPhase::Break;
            self.pending_break = Some(PendingBreak {
                kind: pb.kind,
                break_ms: pb.break_ms,
                phase_start_ms: now_ms,
                phase_end_ms: now_ms + pb.break_ms,
            });
            self.push_segment(SegmentKind::Break, now_ms);
        }
    }

    pub fn end_break_early(&mut self, now_ms: i64) {
        if self.phase != SessionPhase::Break {
            return;
        }
        self.phase = SessionPhase::Work;
        self.pending_break = None;
        self.push_segment(SegmentKind::Work, now_ms);
    }

    pub fn tick(&mut self, now_ms: i64) -> Option<TickEvent> {
        match (self.phase, self.pending_break.clone()) {
            (SessionPhase::Waiting, Some(pb)) if now_ms >= pb.phase_end_ms => {
                self.phase = SessionPhase::BreakReady;
                Some(TickEvent::BreakReadyToAck {
                    break_ms: pb.break_ms,
                })
            }
            (SessionPhase::Break, Some(pb)) if now_ms >= pb.phase_end_ms => {
                self.phase = SessionPhase::BreakDone;
                Some(TickEvent::BreakDoneToAck)
            }
            _ => None,
        }
    }

    pub fn finish(mut self, now_ms: i64) -> SessionRecord {
        if let Some(last) = self.record.segments.last_mut() {
            if last.end_ms.is_none() {
                last.end_ms = Some(now_ms);
            }
        }
        self.record.ended_at_ms = Some(now_ms);
        self.record
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct SegmentTotals {
    count: usize,
    work_ms: i64,
    break_ms: i64,
    work_interrupt_ms: i64,
    break_interrupt_ms: i64,
    breaks_taken: usize,
    interrupts_taken: usize,
}

impl SegmentTotals {
    fn total_ms(self) -> i64 {
        self.work_ms + self.break_ms + self.work_interrupt_ms + self.break_interrupt_ms
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SessionStats {
    pub total_ms: i64,
    pub work_ms: i64,
    pub break_ms: i64,
    pub interrupt_ms: i64,
    pub work_interrupt_ms: i64,
    pub break_interrupt_ms: i64,
    pub work_pct: f64,
    pub break_pct: f64,
    pub interrupt_pct: f64,
    pub breaks_taken: usize,
    pub interrupts_taken: usize,
}

impl SessionStats {
    pub fn ratio_label(&self) -> String {
        if self.break_ms > 0 && self.work_ms > 0 {
            format!("{:.1} : 1", self.work_ms as f64 / self.break_ms as f64)
        } else if self.break_ms > 0 {
            "0 : 1".to_string()
        } else {
            "100% WORK".to_string()
        }
    }
}

impl SessionRecord {
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    fn totals(&self, now_ms: i64) -> SegmentTotals {
        let end_ms = self.ended_at_ms.unwrap_or(now_ms);
        let mut sums = self.closed.get();
        for (i, seg) in self.segments.iter().enumerate().skip(sums.count) {
            let dur = (seg.end_ms.unwrap_or(end_ms) - seg.start_ms).max(0);
            match seg.kind {
                SegmentKind::Break => {
                    sums.break_ms += dur;
                    // A break can span several segments when paused.
                    if i == 0 || self.segments[i - 1].kind != SegmentKind::BreakInterrupt {
                        sums.breaks_taken += 1;
                    }
                }
                SegmentKind::Interrupt => {
                    sums.work_interrupt_ms += dur;
                    sums.interrupts_taken += 1;
                }
                SegmentKind::BreakInterrupt => {
                    sums.break_interrupt_ms += dur;
                    sums.interrupts_taken += 1;
                }
                SegmentKind::Work | SegmentKind::Wait => sums.work_ms += dur,
            }
            // Only extend the contiguous closed prefix, even for older
            // recordings that have a missing end time.
            if seg.end_ms.is_some() && i == sums.count {
                sums.count += 1;
                self.closed.set(sums);
            }
        }
        sums
    }

    pub fn tracked_ms(&self, now_ms: i64) -> i64 {
        self.totals(now_ms).total_ms()
    }

    pub fn compute_stats(&self, now_ms: i64) -> SessionStats {
        let sums = self.totals(now_ms);
        let interrupt_ms = sums.work_interrupt_ms + sums.break_interrupt_ms;
        let total_ms = sums.total_ms();
        let accounted = total_ms.max(1) as f64;
        SessionStats {
            total_ms,
            work_ms: sums.work_ms,
            break_ms: sums.break_ms,
            interrupt_ms,
            work_interrupt_ms: sums.work_interrupt_ms,
            break_interrupt_ms: sums.break_interrupt_ms,
            work_pct: (sums.work_ms as f64 / accounted) * 100.0,
            break_pct: (sums.break_ms as f64 / accounted) * 100.0,
            interrupt_pct: (interrupt_ms as f64 / accounted) * 100.0,
            breaks_taken: sums.breaks_taken,
            interrupts_taken: sums.interrupts_taken,
        }
    }

    pub fn clipboard_report(&self, now_ms: i64) -> String {
        let s = self.compute_stats(now_ms);
        let start_dt = Local
            .timestamp_millis_opt(self.started_at_ms)
            .single()
            .unwrap_or_else(Local::now);
        let date_str = start_dt.format("%Y-%m-%d").to_string();
        let start_clock = start_dt.format("%H:%M").to_string();
        let end_clock = match self.ended_at_ms {
            Some(end) => Local
                .timestamp_millis_opt(end)
                .single()
                .map(|dt| dt.format("%H:%M").to_string())
                .unwrap_or_else(|| "--:--".to_string()),
            None => "Active".to_string(),
        };

        let int_detail = if s.break_interrupt_ms > 0 {
            format!(
                " [Work: {}, Break: {}]",
                format_hms(s.work_interrupt_ms),
                format_hms(s.break_interrupt_ms)
            )
        } else {
            String::new()
        };

        format!(
            "{APP_NAME} SESSION STATS ({date_str} {start_clock}-{end_clock})\n\
             Total Session: {}\n\
             Work Time: {} ({:.1}%)\n\
             Break Time: {} ({:.1}%)\n\
             Interrupted Time: {} ({:.1}%){int_detail}\n\
             Work-to-Break Ratio: {}\n\
             Breaks Taken: {}\n\
             Interrupts: {}",
            format_hms(s.total_ms),
            format_hms(s.work_ms),
            s.work_pct,
            format_hms(s.break_ms),
            s.break_pct,
            format_hms(s.interrupt_ms),
            s.interrupt_pct,
            s.ratio_label(),
            s.breaks_taken,
            s.interrupts_taken
        )
    }
}

pub fn now_millis() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn format_hms(ms: i64) -> String {
    let total_sec = (ms.max(0) / 1000) as u64;
    let hrs = total_sec / 3600;
    let mins = (total_sec % 3600) / 60;
    let secs = total_sec % 60;
    format!("{hrs:02}:{mins:02}:{secs:02}")
}

pub fn format_ms_countdown(ms: i64) -> String {
    let total_sec = ((ms.max(0) + 999) / 1000) as u64;
    let mins = total_sec / 60;
    let secs = total_sec % 60;
    format!("{mins:02}:{secs:02}")
}

pub fn format_minutes_label(min: f64) -> String {
    if min > 0.0 && min < 1.0 {
        format!("{}s", (min * 60.0).round().max(1.0) as u64)
    } else if (min - min.round()).abs() < 1e-6 {
        format!("{}m", min.round() as u64)
    } else {
        format!("{:.1}m", min)
    }
}

pub fn format_break_title(min: f64) -> String {
    if min > 0.0 && min < 1.0 {
        format!("{} SEC BREAK", (min * 60.0).round().max(1.0) as u64)
    } else if (min - min.round()).abs() < 1e-6 {
        format!("{} MIN BREAK", min.round() as u64)
    } else {
        format!("{:.1} MIN BREAK", min)
    }
}

pub fn format_clock(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_totals_only_cache_finished_segments_and_survive_resume() {
        let mut s = ActiveSession::start(0);
        for i in 0..1_000 {
            let now = i * 10_000;
            s.start_interrupt(now + 7_000);
            let stats = s.record.compute_stats(now + 8_000);
            assert_eq!(stats.work_ms, (i + 1) * 7_000);
            assert_eq!(stats.interrupt_ms, i * 3_000 + 1_000);
            assert_eq!(s.record.tracked_ms(now + 9_000), now + 9_000);
            assert_eq!(s.record.closed.get().count, s.record.segments.len() - 1);
            s.end_interrupt(now + 10_000);
        }
        let record = s.finish(10_000_000);
        let stats = record.compute_stats(12_000_000);
        assert_eq!(stats.interrupts_taken, 1_000);
        assert_eq!(stats.total_ms, 10_000_000);
        let json = serde_json::to_string(&record).unwrap();
        assert!(!json.contains("closed"));
        let restored: SessionRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.closed.get().count, 0);
        assert_eq!(restored.compute_stats(20_000_000), stats);
        let resumed = ActiveSession::resume(restored, 20_000_000);
        assert_eq!(resumed.record.tracked_ms(20_000_341), 10_000_341);
        assert_eq!(resumed.record.compute_stats(20_001_500).work_ms, 7_001_500);
    }

    #[test]
    fn editing_office_times_only_moves_neighbours_that_would_overlap() {
        let mut settings = RuthlessSettings::default();
        settings.set_upgrade(1, 18.);
        assert_eq!(settings.upgrade_minutes, [5., 18., 19., 20.]);
        settings.set_upgrade(2, 7.);
        assert_eq!(settings.upgrade_minutes, [5., 6., 7., 20.]);
        settings.set_upgrade(1, 5.25);
        assert_eq!(settings.upgrade_minutes, [5., 5.25, 7., 20.]);
        settings.set_upgrade(0, 65535.);
        assert_eq!(
            settings.upgrade_minutes,
            [65534.97, 65534.98, 65534.99, 65535.]
        );
        settings.set_upgrade(3, 0.01);
        assert_eq!(settings.upgrade_minutes, [0.01, 0.02, 0.03, 0.04]);
    }

    #[test]
    fn office_times_use_hundredths_of_work_minutes() {
        let mut settings = RuthlessSettings::default();
        for (index, minutes) in [0.29, 0.5, 1.25, 2.678].into_iter().enumerate() {
            settings.set_upgrade(index, minutes);
        }
        assert_eq!(settings.upgrade_minutes, [0.29, 0.5, 1.25, 2.68]);
        assert_eq!(settings.upgrade_ms(), [17_400, 30_000, 75_000, 160_800]);
        for invalid in [0., -1., f64::INFINITY, f64::NAN] {
            settings.set_upgrade(2, invalid);
            assert_eq!(settings.upgrade_minutes, [0.29, 0.5, 1.25, 2.68]);
        }
    }

    #[test]
    fn wait_requires_ack_for_break_start_and_break_end() {
        let cfg = AppConfig {
            family: ThemeFamily::default(),
            ruthless: RuthlessSettings::default(),
            short_wait_min: 3.0,
            short_break_min: 5.0,
            ..Default::default()
        };
        let t0 = 1_000_000;
        let mut session = ActiveSession::start(t0);

        // Work 10 minutes, then request short break
        let t1 = t0 + 600_000;
        assert!(session.request_break(BreakKind::Short, &cfg, t1).is_none());
        assert_eq!(session.phase, SessionPhase::Waiting);

        // After 3 minutes wait -> BreakReady (does NOT auto-enter Break)
        let t2 = t1 + 180_000;
        assert_eq!(
            session.tick(t2),
            Some(TickEvent::BreakReadyToAck { break_ms: 300_000 })
        );
        assert_eq!(session.phase, SessionPhase::BreakReady);
        assert_eq!(session.tick(t2 + 5_000), None);

        // User acknowledges break start after 30s -> Break begins for full 5m
        let t2_ack = t2 + 30_000;
        assert!(session.acknowledge(t2_ack));
        assert_eq!(session.phase, SessionPhase::Break);

        // After 5 minutes break -> BreakDone (does NOT auto-enter Work)
        let t3 = t2_ack + 300_000;
        assert_eq!(session.tick(t3), Some(TickEvent::BreakDoneToAck));
        assert_eq!(session.phase, SessionPhase::BreakDone);

        // User acknowledges break end immediately -> back to Work
        assert!(session.acknowledge(t3));
        assert_eq!(session.phase, SessionPhase::Work);

        // Stop session after 2 more minutes work
        let t4 = t3 + 120_000;
        let rec = session.finish(t4);
        let stats = rec.compute_stats(t4);

        // Work = 10m + 3.5m wait/ack + 2m = 15.5m (930_000 ms), Break = 5m (300_000 ms)
        assert_eq!(stats.work_ms, 930_000);
        assert_eq!(stats.break_ms, 300_000);
        assert_eq!(stats.interrupt_ms, 0);
        assert_eq!(stats.breaks_taken, 1);
    }

    #[test]
    fn interrupt_tracks_separately_from_break_and_work() {
        let t0 = 1_700_000_000_000;
        let mut session = ActiveSession::start(t0);

        // Work 5m -> Interrupt 2m -> Work 1m -> Break 2m
        let t1 = t0 + 300_000;
        session.start_interrupt(t1);
        assert_eq!(session.phase, SessionPhase::Interrupted);

        let t2 = t1 + 120_000;
        session.end_interrupt(t2);
        assert_eq!(session.phase, SessionPhase::Work);

        let t3 = t2 + 180_000;
        let rec = session.finish(t3);
        let stats = rec.compute_stats(t3);

        // Total = 10m: Work = 8m (80%), Interrupted = 2m (20%), Break = 0m
        assert_eq!(stats.total_ms, 600_000);
        assert_eq!(stats.work_ms, 480_000);
        assert_eq!(stats.interrupt_ms, 120_000);
        assert_eq!(stats.break_ms, 0);
        assert_eq!(stats.interrupts_taken, 1);

        let report = rec.clipboard_report(t3);
        assert!(report.starts_with("CHRONO-98 SESSION STATS ("));
        assert!(report.contains("Total Session: 00:10:00"));
        assert!(report.contains("Work Time: 00:08:00 (80.0%)"));
        assert!(report.contains("Break Time: 00:00:00 (0.0%)"));
        assert!(report.contains("Interrupted Time: 00:02:00 (20.0%)"));
        assert!(report.contains("Interrupts: 1"));
    }

    #[test]
    fn resume_continues_prior_session_without_counting_stopped_gap() {
        let t0 = 1_700_000_000_000;
        let session = ActiveSession::start(t0);

        // Work 10m, then stop
        let t1 = t0 + 600_000;
        let stored = session.finish(t1);
        assert_eq!(stored.tracked_ms(t1), 600_000);

        // Wait 30m while stopped, then resume for 5m
        let t_resume = t1 + 1_800_000;
        let resumed = ActiveSession::resume(stored, t_resume);
        assert_eq!(resumed.phase, SessionPhase::Work);

        let t2 = t_resume + 300_000;
        assert_eq!(resumed.record.tracked_ms(t2), 900_000);

        let final_rec = resumed.finish(t2);
        let stats = final_rec.compute_stats(t2);
        assert_eq!(stats.total_ms, 900_000);
        assert_eq!(stats.work_ms, 900_000);
        assert_eq!(stats.break_ms, 0);
        assert_eq!(stats.interrupt_ms, 0);
    }

    #[test]
    fn break_interrupt_returns_to_break_with_remaining_time_and_tracks_separately() {
        let cfg = AppConfig::default(); // 3m wait / 5m break
        let t0 = 1_700_000_000_000;
        let mut session = ActiveSession::start(t0);

        // Work 5m, interrupt work for 1m -> returns to Work
        let t1 = t0 + 300_000;
        session.start_interrupt(t1);
        assert_eq!(session.resume_from_interrupt_label(), "RESUME WORK");
        let t2 = t1 + 60_000;
        session.end_interrupt(t2);
        assert_eq!(session.phase, SessionPhase::Work);

        // Request 5m break, skip wait immediately -> enters 5m Break
        let t3 = t2 + 60_000;
        session.request_break(BreakKind::Short, &cfg, t3);
        assert_eq!(session.phase, SessionPhase::Waiting);
        session.skip_wait(t3 + 10_000);
        assert_eq!(session.phase, SessionPhase::Break);

        // After 2m of break, interrupt break for 90s -> resumes Break with 3m remaining
        let t_brk_start = t3 + 10_000;
        let t_bi_start = t_brk_start + 120_000;
        session.start_interrupt(t_bi_start);
        assert_eq!(session.phase, SessionPhase::Interrupted);
        assert_eq!(session.resume_from_interrupt_label(), "RESUME BREAK");

        let t_bi_end = t_bi_start + 90_000;
        session.end_interrupt(t_bi_end);
        assert_eq!(session.phase, SessionPhase::Break);
        let pb = session.pending_break.as_ref().unwrap();
        assert_eq!(pb.phase_end_ms - t_bi_end, 180_000);

        // Finish remaining 3m break -> BreakDone
        assert_eq!(
            session.tick(t_bi_end + 180_000),
            Some(TickEvent::BreakDoneToAck)
        );

        let rec = session.finish(t_bi_end + 180_000);
        let stats = rec.compute_stats(t_bi_end + 180_000);
        assert_eq!(stats.work_interrupt_ms, 60_000);
        assert_eq!(stats.break_interrupt_ms, 90_000);
        assert_eq!(stats.interrupt_ms, 150_000);
        assert_eq!(stats.break_ms, 300_000);
        assert_eq!(stats.breaks_taken, 1);
    }
}

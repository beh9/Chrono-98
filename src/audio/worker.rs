use super::{AudioCmd, Clip, Ticking, TICK_PREVIEW};
use crate::model::now_millis;
use rodio::{
    cpal::{self, traits::HostTrait, DeviceId},
    mixer::Mixer,
    Device, DeviceSinkBuilder, DeviceSinkError, DeviceTrait, MixerDeviceSink, Player, Source,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
        Arc,
    },
    time::Duration,
};

// CoreAudio can pause a disconnected default stream without forwarding an
// error. Check the route even when the UI sends nothing (e.g. a pinned timer).
const OUTPUT_CHECK: Duration = Duration::from_millis(500);

fn open(device: Device, failed: Arc<AtomicBool>) -> Result<MixerDeviceSink, DeviceSinkError> {
    // Try alternate formats on the selected device only. During a switch
    // another available device may still be the old pair of headphones.
    let mut sink = DeviceSinkBuilder::from_device(device)?
        .with_buffer_size(cpal::BufferSize::Default)
        .with_error_callback(move |_| failed.store(true, Ordering::Relaxed))
        .open_sink_or_fallback()?;
    sink.log_on_drop(false);
    Ok(sink)
}

fn start(mixer: &Mixer, source: Box<dyn Source + Send>, volume: f32) -> Player {
    // The mixer reads the queue's sample rate and channel count on
    // attachment. Populate it first so the very first span is correct.
    let (player, queue) = Player::new();
    player.set_volume(volume);
    player.append(source);
    mixer.add(queue);
    player
}

struct Output<S> {
    id: Option<DeviceId>,
    failed: Arc<AtomicBool>,
    sink: S,
}

// A preview may be a long imported recording. Only resume the part that
// would still be playing. Button presses must never queue up during an outage.
struct Preview {
    clip: Clip,
    volume: f32,
    started_ms: i64,
    duration: Duration,
}

impl Preview {
    fn elapsed(&self, now: i64) -> Duration {
        Duration::from_millis((now - self.started_ms).max(0) as u64)
    }

    fn resume(&self, mixer: &Mixer, now: i64) -> Option<Player> {
        let mut source = self.clip.source(false)?;
        let elapsed = self.elapsed(now);
        // The tick preview is a short, time-limited repeat. Skipping preserves
        // its original end, including the pause after the last stroke.
        if matches!(self.clip, Clip::TickPreview(_)) {
            source = Box::new(source.skip_duration(elapsed));
        } else {
            source.try_seek(elapsed).ok()?;
        }
        Some(start(mixer, source, self.volume))
    }
}

// Players belong to one mixer. Keep the timer's requests outside this struct
// so losing an output cannot cancel an unacknowledged alarm or a live clock.
#[derive(Default)]
struct Players {
    preview: Option<Player>,
    click: Option<Player>,
    alarm: Option<Player>,
    ticks: Option<Player>,
    last_position: Option<Duration>,
}

impl Players {
    // A quick disconnect/reconnect can leave the same device ID at both
    // checks. Every live player advances even through the silence between beats.
    fn stalled(&mut self) -> bool {
        let position = [&self.alarm, &self.ticks, &self.preview, &self.click]
            .into_iter()
            .flatten()
            .find(|p| !p.empty())
            .map(Player::get_pos);
        let previous = self.last_position;
        self.last_position = position;
        position.is_some() && previous == position
    }
}

struct Playback<S> {
    output: Option<Output<S>>,
    players: Players,
    preview: Option<Preview>,
    alarm: Option<(Clip, f32)>,
    ticks: Option<Ticking>,
    mixer: fn(&S) -> &Mixer,
}

impl<S> Playback<S> {
    fn new(mixer: fn(&S) -> &Mixer) -> Self {
        Self {
            output: None,
            players: Players::default(),
            preview: None,
            alarm: None,
            ticks: None,
            mixer,
        }
    }

    fn active(&self) -> bool {
        self.alarm.is_some()
            || self.ticks.is_some()
            || self.preview.is_some()
            || self.players.preview.as_ref().is_some_and(|p| !p.empty())
            || self.players.click.as_ref().is_some_and(|p| !p.empty())
    }

    fn disconnect(&mut self) {
        if self.players.preview.as_ref().is_some_and(Player::empty) {
            self.preview = None;
        }
        self.players = Players::default();
        self.output = None;
    }

    fn connect(
        &mut self,
        id: Option<DeviceId>,
        open: impl FnOnce(Arc<AtomicBool>) -> Result<S, DeviceSinkError>,
    ) -> Result<(), DeviceSinkError> {
        if let Some(out) = &self.output {
            if out.id == id && !out.failed.load(Ordering::Relaxed) {
                return Ok(());
            }
        }
        self.disconnect();
        let failed = Arc::new(AtomicBool::new(false));
        let sink = open(failed.clone())?;
        self.output = Some(Output { id, failed, sink });
        Ok(())
    }

    fn apply(&mut self, cmd: AudioCmd, now: i64) {
        // Honour stops and replacements even when there is no output.
        self.players.last_position = None;
        let mixer = self.output.as_ref().map(|out| (self.mixer)(&out.sink));
        match cmd {
            AudioCmd::Alarm(clip, volume) => {
                self.alarm = Some((clip, volume));
                self.players.alarm = None;
            }
            AudioCmd::StopLoop => {
                self.alarm = None;
                self.players.alarm = None;
            }
            AudioCmd::Ticks(plan) => {
                self.ticks = plan;
                self.players.ticks = None;
            }
            AudioCmd::Preview(clip, volume) => {
                self.preview = None;
                self.players.preview = None;
                if let Some(source) = clip.source(false) {
                    let duration = match clip {
                        Clip::TickPreview(_) => Some(TICK_PREVIEW),
                        _ => source.total_duration(),
                    };
                    self.preview = duration.map(|duration| Preview {
                        clip,
                        volume,
                        started_ms: now,
                        duration,
                    });
                    self.players.preview = mixer.map(|m| start(m, source, volume));
                }
            }
            AudioCmd::StopPreview => {
                self.preview = None;
                self.players.preview = None;
            }
            AudioCmd::Click(clip, volume) => {
                self.players.click =
                    mixer.and_then(|m| Some(start(m, clip.source(false)?, volume)));
            }
        }
    }

    fn update(&mut self, cmd: Option<AudioCmd>, now: i64) {
        if let Some(cmd) = cmd {
            self.apply(cmd, now);
        }
        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.elapsed(now) >= p.duration)
            || self.players.preview.as_ref().is_some_and(Player::empty)
        {
            self.preview = None;
        }
        if self
            .ticks
            .and_then(|t| t.until_ms)
            .is_some_and(|end| now >= end)
        {
            self.ticks = None;
            self.players.ticks = None;
        }

        // Recreate only missing players. Healthy channels keep their sample
        // clocks when an unrelated sound or a periodic check comes in.
        let Some(out) = &self.output else { return };
        let mixer = (self.mixer)(&out.sink);
        if let (None, Some((clip, volume))) = (&self.players.alarm, &self.alarm) {
            self.players.alarm = clip.alarm().map(|source| start(mixer, source, *volume));
        }
        if let (None, Some(plan)) = (&self.players.ticks, self.ticks) {
            self.players.ticks = plan
                .source(now)
                .map(|source| start(mixer, source, plan.volume));
            if self.players.ticks.is_none() {
                self.ticks = None;
            }
        }
        if let (None, Some(preview)) = (&self.players.preview, &self.preview) {
            self.players.preview = preview.resume(mixer, now);
            if self.players.preview.is_none() {
                self.preview = None;
            }
        }
    }

    fn run(mut self, rx: Receiver<AudioCmd>, mut refresh: impl FnMut(&mut Self)) {
        loop {
            // Sleep indefinitely while idle. A live loop keeps the worker
            // ticking through a gap with no default device or a failed open.
            let event = if self.output.is_some() || self.active() {
                rx.recv_timeout(OUTPUT_CHECK)
            } else {
                rx.recv().map_err(RecvTimeoutError::from)
            };
            let cmd = match event {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    if !self.active() || self.players.stalled() {
                        self.disconnect();
                    }
                    if !self.active() {
                        continue;
                    }
                    None
                }
            };
            // Acknowledging an alarm must not first reopen it on another output.
            if !matches!(
                cmd,
                Some(AudioCmd::StopLoop | AudioCmd::StopPreview | AudioCmd::Ticks(None))
            ) {
                refresh(&mut self);
            }
            self.update(cmd, now_millis());
        }
    }
}

pub(super) fn run(rx: Receiver<AudioCmd>) {
    let host = cpal::default_host();
    let mut reported_error = false;
    Playback::new(MixerDeviceSink::mixer).run(rx, |playback| {
        let Some(device) = host.default_output_device() else {
            playback.disconnect();
            return;
        };
        match playback.connect(device.id().ok(), |failed| open(device, failed)) {
            Ok(()) => reported_error = false,
            Err(e) if !reported_error => {
                eprintln!("Unable to open audio output: {e}");
                reported_error = true;
            }
            Err(_) => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CyberSound, TickSound};
    use rodio::mixer::{mixer, MixerSource};

    fn playback() -> Playback<Mixer> {
        Playback::new(|m| m)
    }

    fn id(name: &str) -> Option<DeviceId> {
        Some(DeviceId(cpal::default_host().id(), name.into()))
    }

    fn connect(audio: &mut Playback<Mixer>, name: &str, rate: u32) -> MixerSource {
        let (sink, samples) = mixer(1.try_into().unwrap(), rate.try_into().unwrap());
        audio.connect(id(name), |_| Ok(sink)).unwrap();
        samples
    }

    fn alarm() -> AudioCmd {
        AudioCmd::Alarm(Clip::Cyber(CyberSound::IncomingCall), 0.4)
    }

    fn ticks(until_ms: Option<i64>) -> AudioCmd {
        AudioCmd::Ticks(Some(Ticking {
            sound: TickSound::Circuit,
            volume: 0.25,
            origin_ms: 100,
            until_ms,
        }))
    }

    #[test]
    fn worker_retries_an_unavailable_then_silently_stalled_device_without_ui_commands() {
        use std::{sync::mpsc, thread};

        let (tx, rx) = mpsc::channel();
        let (rendered, result) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut attempts = 0;
            let mut samples = None::<MixerSource>;
            playback().run(rx, |audio| {
                // The first open fails. The next stream opens but never pulls
                // a sample. Only a third open on the same ID can recover.
                if attempts == 3 {
                    if let Some(source) = samples.take() {
                        let _ = rendered.send(source.take(1600).any(|v| v.abs() > 0.01));
                    }
                    return;
                }
                let _ = audio.connect(id("headphones"), |_| {
                    attempts += 1;
                    if attempts == 1 {
                        return Err(DeviceSinkError::NoDevice);
                    }
                    let (sink, source) = mixer(1.try_into().unwrap(), 16_000.try_into().unwrap());
                    samples = Some(source);
                    Ok(sink)
                });
            });
        });
        tx.send(alarm()).unwrap();
        assert!(result.recv_timeout(Duration::from_secs(6)).unwrap());
        drop(tx);
        worker.join().unwrap();
    }

    #[test]
    fn changing_default_moves_the_alarm_without_another_ui_command() {
        let mut audio = playback();
        let mut headphones = connect(&mut audio, "headphones", 48_000);
        audio.update(Some(alarm()), 0);
        assert!(headphones.by_ref().take(4800).any(|v| v.abs() > 0.01));
        assert!(!audio.players.stalled());
        // Advance through a complete repeat including its silent gap.
        assert_eq!(headphones.by_ref().take(48_000 * 7).count(), 48_000 * 7);
        assert!(!audio.players.stalled());
        audio
            .connect(id("headphones"), |_| panic!("reopened a healthy output"))
            .unwrap();

        let mut speakers = connect(&mut audio, "speakers", 16_000);
        audio.update(None, 100);
        assert!(headphones.take(4800).count() < 4800);
        assert_eq!(audio.players.alarm.as_ref().unwrap().volume(), 0.4);
        assert!(speakers.by_ref().take(1600).any(|v| v.abs() > 0.01));
        audio.update(Some(AudioCmd::StopLoop), 200);
        assert!(!audio.active());
        assert!(speakers.take(1600).count() < 1600);
    }

    #[test]
    fn clock_recovers_on_the_next_digit_and_expires_even_without_a_device() {
        let mut audio = playback();
        let _old = connect(&mut audio, "headphones", 48_000);
        audio.update(Some(ticks(Some(3100))), 0);
        assert!(audio
            .connect(id("speakers"), |_| Err(DeviceSinkError::NoDevice))
            .is_err());
        audio.update(None, 500);
        assert!(audio.output.is_none() && audio.active());
        let mut speakers = connect(&mut audio, "speakers", 16_000);
        audio.update(None, 850);
        assert!(speakers.by_ref().take(250 * 16).all(|v| v == 0.));
        assert!(speakers.by_ref().take(100 * 16).any(|v| v.abs() > 0.001));
        assert!(audio
            .connect(id("headphones"), |_| Err(DeviceSinkError::NoDevice))
            .is_err());
        audio.update(None, 3100);
        assert!(!audio.active());
    }

    #[test]
    fn failure_on_same_device_recovers_only_live_requests() {
        let mut audio = playback();
        let _first = connect(&mut audio, "speakers", 16_000);
        audio.update(Some(alarm()), 0);
        audio.update(Some(AudioCmd::Preview(Clip::RuthlessClick, 1.)), 1);
        audio.update(Some(AudioCmd::Click(Clip::RuthlessClick, 1.)), 2);
        let failed = audio.output.as_ref().unwrap().failed.clone();
        failed.store(true, Ordering::Relaxed);
        let second = connect(&mut audio, "speakers", 16_000);
        audio.update(None, 500);
        let out = &audio.players;
        assert!(out.preview.is_none() && out.click.is_none());
        assert!(second.take(1600).any(|v| v.abs() > 0.01));
        failed.store(true, Ordering::Relaxed);
        audio
            .connect(id("speakers"), |_| panic!("error on old stream"))
            .unwrap();
    }

    #[test]
    fn a_playing_preview_continues_at_its_elapsed_time_and_stop_cancels_it() {
        let mut audio = playback();
        let preview = Clip::Cyber(CyberSound::IncomingCall);
        let expected = preview.source(false).unwrap().skip(8_000).take(1600);
        let _headphones = connect(&mut audio, "headphones", 48_000);
        audio.update(Some(AudioCmd::Preview(preview, 0.5)), 100);
        audio.disconnect();
        let speakers = connect(&mut audio, "speakers", 16_000);
        audio.update(None, 600);
        assert!(speakers.take(1600).eq(expected.map(|s| s * 0.5)));
        audio.disconnect();
        audio.update(Some(AudioCmd::StopPreview), 650);
        assert!(!audio.active());
        let mut headphones = connect(&mut audio, "headphones", 48_000);
        audio.update(None, 700);
        assert_eq!(headphones.next(), None);
    }

    #[test]
    fn a_tick_preview_started_offline_keeps_its_original_end() {
        let mut audio = playback();
        let preview = Clip::TickPreview(TickSound::WallClock);
        let expected = preview.source(false).unwrap().skip(16_000);
        audio.update(Some(AudioCmd::Preview(preview, 1.)), 100);
        let mut speakers = connect(&mut audio, "speakers", 16_000);
        audio.update(None, 1100);
        for sample in expected {
            assert_eq!(speakers.next(), Some(sample));
        }
        assert!(speakers.take(16_000).all(|s| s == 0.));
        audio.update(None, 2350);
        assert!(!audio.active());
    }

    #[test]
    fn stopping_during_an_outage_cancels_pending_audio() {
        let mut audio = playback();
        for (play, stop) in [
            (alarm(), AudioCmd::StopLoop),
            (ticks(None), AudioCmd::Ticks(None)),
        ] {
            audio.update(Some(play), 0);
            assert!(audio.active());
            audio.update(Some(stop), 500);
            assert!(!audio.active());
        }
        let mut speakers = connect(&mut audio, "speakers", 16_000);
        audio.update(None, 1000);
        assert_eq!(speakers.next(), None);
        audio.update(Some(AudioCmd::Click(Clip::RuthlessClick, 0.3)), 1001);
        assert!(speakers.take(2000).any(|v| v.abs() > 0.01));
    }
}

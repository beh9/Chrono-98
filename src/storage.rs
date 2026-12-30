#[cfg(feature = "file-dialog")]
use crate::model::now_millis;
use crate::model::{AppConfig, CustomClip, SessionRecord};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PersistedState {
    pub config: AppConfig,
    pub last_session: Option<SessionRecord>,
}

fn project_dir(qualifier: &str, organization: &str, application: &str) -> PathBuf {
    ProjectDirs::from(qualifier, organization, application)
        .map(|proj| proj.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(format!(".{}_data", application.to_ascii_lowercase())))
}

fn data_dir() -> PathBuf {
    let dir = project_dir("app", "", env!("CARGO_PKG_NAME"));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn clips_dir() -> PathBuf {
    let dir = data_dir().join("clips");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_state() -> PersistedState {
    // The previous identifier is only used to import existing installations.
    load_state_from(&data_dir(), &project_dir("ai", "chrono2077", "CHRONO2077"))
}

fn load_state_from(dir: &Path, previous: &Path) -> PersistedState {
    let path = dir.join("state.json");
    match fs::read(&path) {
        Ok(raw) => return serde_json::from_slice(&raw).unwrap_or_default(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return PersistedState::default(),
    }

    let Some(mut state) = fs::read(previous.join("state.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<PersistedState>(&raw).ok())
    else {
        return PersistedState::default();
    };

    // Imports store absolute paths. Keep the original library intact and
    // switch each reference only once its managed copy is available.
    let old_clips = previous.join("clips");
    let clips = dir.join("clips");
    for clip in &mut state.config.custom_clips {
        if clip.file_path.parent() != Some(&old_clips) {
            continue;
        }
        if let Some(name) = clip.file_path.file_name() {
            let dest = clips.join(name);
            if fs::create_dir_all(&clips).is_ok()
                && !dest.exists()
                && fs::copy(&clip.file_path, &dest).is_ok()
            {
                clip.file_path = dest;
            }
        }
    }
    if let Err(err) = write_state(&path, &state) {
        eprintln!("Unable to import previous settings: {err}");
    }
    state
}

pub fn save_state(config: &AppConfig, last_session: &Option<SessionRecord>) -> io::Result<()> {
    let state = PersistedState {
        config: config.clone(),
        last_session: last_session.clone(),
    };
    write_state(&data_dir().join("state.json"), &state)
}

fn write_state(path: &Path, state: &PersistedState) -> io::Result<()> {
    let json = serde_json::to_vec_pretty(state)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, json)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg(feature = "file-dialog")]
/// Copies a user-selected audio file into the app's persistent clips directory
/// so it stays playable even if the original file is moved or deleted.
pub fn import_custom_clip(source: &Path) -> Result<CustomClip, String> {
    if !source.exists() {
        return Err("Selected audio file does not exist.".to_string());
    }

    let orig_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("custom_clip.wav")
        .to_string();

    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip");
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("wav");

    let clean_stem: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();

    let id = format!("clip_{}", now_millis());
    let dest_name = format!("{}_{}.{}", clean_stem, now_millis(), ext);
    let dest_path = clips_dir().join(dest_name);

    fs::copy(source, &dest_path).map_err(|e| format!("Failed to copy audio clip: {e}"))?;

    Ok(CustomClip {
        id,
        name: orig_name,
        file_path: dest_path,
    })
}

pub fn remove_custom_clip_file(clip: &CustomClip) {
    // A clip imported by this app is a direct child of the library directory.
    if clip.file_path.parent() == Some(clips_dir().as_path()) {
        let _ = fs::remove_file(&clip.file_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ClickSet, Corporation, Cue, CyberSound, GameSound, RuthlessSettings, SoundChoice,
        ThemeFamily, ThemePreset, TickSettings, TickSound,
    };

    #[test]
    fn first_launch_uses_techno_and_later_launches_restore_the_saved_choice() {
        let root = std::env::temp_dir().join(format!("chrono-98-defaults-{}", std::process::id()));
        let previous = root.join("previous");
        fs::create_dir(&root).unwrap();
        let mut state = load_state_from(&root, &previous);
        let c = &state.config;
        assert_eq!(c.family, ThemeFamily::Ruthless);
        assert_eq!(c.ruthless.corporation, Corporation::Techno);
        assert_eq!(
            c.alert(Cue::Start),
            SoundChoice::Game(GameSound::Signature(Corporation::Techno))
        );
        assert_eq!(
            c.alert(Cue::End),
            SoundChoice::Game(GameSound::Warning(Corporation::Techno))
        );

        state.config.ruthless.corporation = Corporation::Organic;
        for family in [ThemeFamily::Ruthless, ThemeFamily::Cyberpunk] {
            state.config.family = family;
            write_state(&root.join("state.json"), &state).unwrap();
            assert_eq!(load_state_from(&root, &previous).config, state.config);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn first_launch_copies_saved_state_and_only_managed_clips() {
        let root = std::env::temp_dir().join(format!("chrono-98-import-{}", std::process::id()));
        let previous = root.join("previous");
        let current = root.join("current");
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(previous.join("clips")).unwrap();
        fs::create_dir(&current).unwrap();
        let old_clip = previous.join("clips/tone.wav");
        let external = root.join("other.wav");
        fs::write(&old_clip, b"tone").unwrap();
        fs::write(&external, b"other").unwrap();
        let mut saved = PersistedState::default();
        saved.config.family = ThemeFamily::Ruthless;
        saved.config.custom_clips = vec![
            CustomClip {
                id: "a".into(),
                name: "Tone".into(),
                file_path: old_clip.clone(),
            },
            CustomClip {
                id: "b".into(),
                name: "Other".into(),
                file_path: external.clone(),
            },
        ];
        saved.last_session = Some(crate::model::ActiveSession::start(100).finish(1100));
        write_state(&previous.join("state.json"), &saved).unwrap();

        let mut imported = load_state_from(&current, &previous);
        assert_eq!(imported.config.family, ThemeFamily::Ruthless);
        assert_eq!(
            imported.last_session.as_ref().unwrap().tracked_ms(2000),
            1000
        );
        let new_clip = current.join("clips/tone.wav");
        assert_eq!(imported.config.custom_clips[0].file_path, new_clip);
        assert_eq!(imported.config.custom_clips[1].file_path, external);
        assert_eq!(fs::read(&new_clip).unwrap(), b"tone");
        assert_eq!(fs::read(&old_clip).unwrap(), b"tone");
        assert!(!current.join("clips/other.wav").exists());

        // A later launch must use the new settings and leave its library alone.
        imported.config.family = ThemeFamily::Cyberpunk;
        write_state(&current.join("state.json"), &imported).unwrap();
        fs::write(&new_clip, b"updated").unwrap();
        assert_eq!(load_state_from(&current, &previous).config, imported.config);
        assert_eq!(fs::read(new_clip).unwrap(), b"updated");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn existing_corporations_inherit_the_original_schedule_and_new_artwork() {
        let old = r#"{"corporation":"Medieval","motion":false,"volume":0.17}"#;
        let s: crate::model::RuthlessSettings = serde_json::from_str(old).unwrap();
        assert_eq!(s.corporation, Corporation::Medieval);
        assert!(!s.motion);
        assert_eq!(s.volume, 0.17);
        assert_eq!(s.upgrade_minutes, [5., 10., 15., 20.]);
        assert!(s.news_art);
        assert_eq!(s.clicks, ClickSet::Ruthless);
    }

    #[test]
    fn whole_minute_upgrade_schedules_load_and_accept_fractional_edits() {
        let old = r#"{"upgrade_minutes":[2,8,12,61]}"#;
        let mut s: RuthlessSettings = serde_json::from_str(old).unwrap();
        assert_eq!(s.upgrade_minutes, [2., 8., 12., 61.]);
        s.set_upgrade(1, 7.25);
        let saved = serde_json::to_string(&s).unwrap();
        let restored: RuthlessSettings = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.upgrade_minutes, [2., 7.25, 12., 61.]);
    }

    #[test]
    fn retired_alerts_are_replaced_by_slot_without_losing_saved_state() {
        let old = r#"{
            "config":{
                "family":"Ruthless","theme":"DogtownRust","short_wait_min":17,"volume":0.33,
                "sound_start":{"Builtin":"ZenBell"},"sound_end":{"Cyber":"HoloCall"},
                "cyberpunk_clicks":false,
                "ruthless":{
                    "corporation":"Techno","clicks":true,"volume":0.41,
                    "sound_start":{"Cyber":"BreachWarning"},"sound_end":{"Builtin":"CyberChime"}
                },
                "custom_clips":[{"id":"piano","name":"Piano","file_path":"piano.wav"}]
            },
            "last_session":{"started_at_ms":10,"ended_at_ms":1234,
               "segments":[{"kind":"Work","start_ms":10,"end_ms":1234}]}
        }"#;
        let state: PersistedState = serde_json::from_str(old).unwrap();
        let c = &state.config;
        assert_eq!(c.family, ThemeFamily::Ruthless);
        assert_eq!(c.ruthless.corporation, Corporation::Techno);
        assert_eq!(c.ruthless.sound_start, SoundChoice::FollowTheme);
        assert_eq!(c.ruthless.sound_end, SoundChoice::FollowTheme);
        assert_eq!(c.ruthless.clicks, ClickSet::Ruthless);
        assert_eq!(c.ruthless.volume, 0.41);
        assert_eq!(c.theme, ThemePreset::DogtownRust);
        assert_eq!(c.short_wait_min, 17.);
        assert_eq!(c.sound_start, SoundChoice::CYBER_START);
        assert_eq!(c.sound_end, SoundChoice::CYBER_END);
        assert_eq!(c.cyberpunk_clicks, ClickSet::Muted);
        assert_eq!(c.volume, 0.33);
        assert_eq!(c.custom_clips[0].id, "piano");
        assert_eq!(state.last_session.as_ref().unwrap().tracked_ms(2000), 1224);
        let saved = serde_json::to_value(&state).unwrap();
        assert_eq!(saved["config"]["ruthless"]["clicks"], "Ruthless");
        assert_eq!(saved["config"]["cyberpunk_clicks"], "Muted");
        assert_eq!(
            serde_json::from_value::<PersistedState>(saved)
                .unwrap()
                .config,
            *c
        );
    }

    #[test]
    fn previous_click_set_name_loads_in_both_themes_and_saves_under_the_new_name() {
        let old = r#"{
            "cyberpunk_clicks":"Boardroom",
            "ruthless":{"clicks":"Boardroom","corporation":"Fire"}
        }"#;
        let config: AppConfig = serde_json::from_str(old).unwrap();
        assert_eq!(config.cyberpunk_clicks, ClickSet::Ruthless);
        assert_eq!(config.ruthless.clicks, ClickSet::Ruthless);
        assert_eq!(config.ruthless.corporation, Corporation::Fire);
        let saved = serde_json::to_value(config).unwrap();
        assert_eq!(saved["cyberpunk_clicks"], "Ruthless");
        assert_eq!(saved["ruthless"]["clicks"], "Ruthless");
    }

    #[test]
    fn legacy_checkboxes_and_automatic_alerts_respect_the_owning_theme() {
        let old = r#"{
            "cyberpunk_clicks":true,
            "sound_start":"FollowTheme","sound_end":"Muted",
            "ruthless":{"clicks":false,"sound_end":{"Custom":"piano"}}
        }"#;
        let c: AppConfig = serde_json::from_str(old).unwrap();
        assert_eq!(c.cyberpunk_clicks, ClickSet::Cyberpunk);
        assert_eq!(c.sound_start, SoundChoice::CYBER_START);
        assert_eq!(c.sound_end, SoundChoice::Muted);
        assert_eq!(c.ruthless.clicks, ClickSet::Muted);
        assert_eq!(c.ruthless.sound_start, SoundChoice::FollowTheme);
        assert_eq!(c.ruthless.sound_end, SoundChoice::Custom("piano".into()));
    }

    #[test]
    fn legacy_settings_start_silent_and_ticks_save_and_reset_per_theme() {
        let old = r#"{"volume":0.42,"ruthless":{"volume":0.67}}"#;
        let mut c: AppConfig = serde_json::from_str(old).unwrap();
        let off = TickSettings {
            sound: TickSound::Off,
            volume: 0.25,
        };
        assert_eq!(c.cyberpunk_ticking, off);
        assert_eq!(c.ruthless.ticking, off);
        let cyber = TickSettings {
            sound: TickSound::Clockwork,
            volume: 0.35,
        };
        let retro = TickSettings {
            sound: TickSound::WallClock,
            volume: 0.45,
        };
        c.cyberpunk_ticking = cyber;
        c.ruthless.ticking = retro;
        let saved = serde_json::to_string(&c).unwrap();
        let mut loaded: AppConfig = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded, c);
        assert_eq!(loaded.ticking(), cyber);
        loaded.family = ThemeFamily::Ruthless;
        assert_eq!(loaded.ticking(), retro);
        loaded.reset_selected();
        assert_eq!(loaded.ticking(), off);
        assert_eq!(loaded.cyberpunk_ticking, cyber);
        loaded.ruthless.ticking = retro;
        loaded.family = ThemeFamily::Cyberpunk;
        loaded.reset_selected();
        assert_eq!(loaded.ticking(), off);
        assert_eq!(loaded.ruthless.ticking, retro);
    }

    #[test]
    fn unavailable_tick_only_mutes_that_clock() {
        let raw = r#"{
            "config": {
                "cyberpunk_ticking":{"sound":"Unknown","volume":0.35},
                "ruthless":{"ticking":{"sound":"Techno"}},
                "short_break_min":9
            },
            "last_session":{"started_at_ms":10,"ended_at_ms":1234,
                "segments":[{"kind":"Work","start_ms":10,"end_ms":1234}]}
        }"#;
        let mut state: PersistedState = serde_json::from_str(raw).unwrap();
        assert_eq!(state.config.tick_playback(), None);
        assert_eq!(state.config.ticking().volume, 0.35);
        assert_eq!(state.config.short_break_min, 9.);
        state.config.family = ThemeFamily::Ruthless;
        assert_eq!(state.config.ticking().sound, TickSound::Techno);
        assert_eq!(state.config.ticking().volume, 0.25);
        assert_eq!(state.last_session.unwrap().tracked_ms(2000), 1224);
    }

    #[test]
    fn shared_alerts_and_click_sets_round_trip_and_reset_independently() {
        let clockwork = SoundChoice::Game(GameSound::Signature(Corporation::Clockwork));
        let mut c = AppConfig {
            family: ThemeFamily::Cyberpunk,
            cyberpunk_clicks: ClickSet::Ruthless,
            sound_start: clockwork.clone(),
            sound_end: SoundChoice::Game(GameSound::Title),
            ruthless: RuthlessSettings {
                corporation: Corporation::Medieval,
                clicks: ClickSet::Cyberpunk,
                sound_end: SoundChoice::CYBER_START,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(c.click_set(), ClickSet::Ruthless);
        assert_eq!(c.alert(Cue::Start), clockwork);
        c.family = ThemeFamily::Ruthless;
        assert_eq!(c.click_set(), ClickSet::Cyberpunk);
        for sound in CyberSound::ALL {
            c.ruthless.sound_start = SoundChoice::Cyber(sound);
            let saved = serde_json::to_string(&c).unwrap();
            let loaded = serde_json::from_str::<AppConfig>(&saved).unwrap();
            assert_eq!(loaded, c);
            assert_eq!(loaded.alert(Cue::Start), SoundChoice::Cyber(sound));
        }
        c.reset_selected();
        assert_eq!(c.click_set(), ClickSet::Ruthless);
        assert_eq!(c.ruthless.corporation, Corporation::Techno);
        assert_eq!(c.ruthless.sound_start, SoundChoice::FollowTheme);
        assert_eq!(c.cyberpunk_clicks, ClickSet::Ruthless);
        assert_eq!(c.sound_start, clockwork);
        c.ruthless.clicks = ClickSet::Muted;
        c.ruthless.sound_end = SoundChoice::CYBER_START;
        c.family = ThemeFamily::Cyberpunk;
        c.reset_selected();
        assert_eq!(c.ruthless.clicks, ClickSet::Muted);
        assert_eq!(c.ruthless.sound_end, SoundChoice::CYBER_START);
        assert_eq!(c.click_set(), ClickSet::Cyberpunk);
        assert_eq!(c.alert(Cue::Start), SoundChoice::CYBER_START);
        assert_eq!(c.alert(Cue::End), SoundChoice::CYBER_END);
    }

    #[test]
    fn legacy_configuration_loads_and_both_sound_banks_round_trip() {
        let old = r#"{
            "config":{
                "short_wait_min":4,"short_break_min":8,"long_wait_min":10,"long_break_min":25,
                "sound_start":{"Custom":"piano"},"sound_end":"Muted","volume":0.23,
                "custom_clips":[{"id":"piano","name":"Piano","file_path":"piano.wav"}],
                "theme":"NeonSprawl"
            },
            "last_session":{"started_at_ms":10,"ended_at_ms":1234,
               "segments":[{"kind":"Work","start_ms":10,"end_ms":1234}]}
        }"#;
        let mut state: PersistedState = serde_json::from_str(old).unwrap();
        let c = &mut state.config;
        assert_eq!(c.family, ThemeFamily::Cyberpunk);
        assert_eq!(c.click_set(), ClickSet::Cyberpunk);
        assert_eq!(c.theme, ThemePreset::NeonSprawl);
        assert_eq!(c.alert(Cue::Start), SoundChoice::Custom("piano".into()));
        assert_eq!(c.alert(Cue::End), SoundChoice::Muted);
        c.family = ThemeFamily::Ruthless;
        c.ruthless.corporation = Corporation::Evil;
        c.ruthless.motion = false;
        c.ruthless.clicks = ClickSet::Muted;
        c.ruthless.scanlines = false;
        c.ruthless.upgrade_minutes = [3., 8., 12., 61.];
        c.ruthless.news_art = false;
        c.ruthless.volume = 0.47;
        c.ruthless.sound_end = SoundChoice::Game(GameSound::Title);
        let path = std::env::temp_dir().join(format!(
            "chrono-98-settings-test-{}.json",
            std::process::id()
        ));
        write_state(&path, &state).unwrap();
        let saved: PersistedState = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(saved.config, state.config);
        assert_eq!(saved.last_session.unwrap().tracked_ms(5000), 1224);
        let mut c = saved.config;
        assert_eq!(c.volume(), 0.47);
        assert_eq!(
            c.alert(Cue::Start),
            SoundChoice::Game(GameSound::Signature(Corporation::Evil))
        );
        assert_eq!(c.alert(Cue::End), SoundChoice::Game(GameSound::Title));
        c.family = ThemeFamily::Cyberpunk;
        assert_eq!(c.volume(), 0.23);
        assert_eq!(c.alert(Cue::End), SoundChoice::Muted);
        c.ruthless.sound_start = SoundChoice::Custom("piano".into());
        c.forget_clip("piano");
        assert_eq!(c.sound_start, SoundChoice::CYBER_START);
        assert_eq!(c.ruthless.sound_start, SoundChoice::FollowTheme);
        assert!(c.custom_clips.is_empty());
        c.reset_selected();
        assert_eq!(c.ruthless.corporation, Corporation::Evil);
        assert_eq!(c.ruthless.volume, 0.47);
        assert_eq!(c.ruthless.upgrade_minutes, [3., 8., 12., 61.]);
        assert!(!c.ruthless.news_art);
        c.family = ThemeFamily::Ruthless;
        c.reset_selected();
        assert_eq!(c.ruthless.upgrade_minutes, [5., 10., 15., 20.]);
        assert!(c.ruthless.news_art);
    }
}

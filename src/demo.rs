//! An isolated, interactive preview that never reads or changes the user's records.
use crate::controller::Controller;
use crate::model::{ActiveSession, BreakKind, Corporation, ThemeFamily, ThemePreset};

pub fn setup(state: &mut Controller, mode: &str, now: i64) {
    let mode = if let Some(rest) = mode.strip_prefix("ruthless") {
        state.config.family = ThemeFamily::Ruthless;
        let rest = rest.trim_start_matches('-');
        let (corp, phase) = rest.split_once(':').unwrap_or((rest, ""));
        if let Some(c) = Corporation::ALL
            .into_iter()
            .find(|c| c.name().eq_ignore_ascii_case(corp))
        {
            state.config.ruthless.corporation = c;
            phase
        } else {
            rest
        }
    } else {
        // Unprefixed demo names explicitly preview Cyberpunk.
        state.config.family = ThemeFamily::Cyberpunk;
        mode
    };
    if mode == "theme-sprawl" {
        state.config.theme = ThemePreset::NeonSprawl;
    }
    if mode.is_empty() || mode == "home-empty" {
        return;
    }

    let min = 60_000;
    if mode == "upgrade" && state.config.family == ThemeFamily::Ruthless {
        let first = state.config.ruthless.upgrade_ms()[0];
        state.active_session = Some(ActiveSession::start(now - first + 3_000));
        return;
    }
    let start = now - 46 * min;
    let mut s = ActiveSession::start(start);
    s.request_break(BreakKind::Short, &state.config, start + 18 * min);
    s.tick(start + 21 * min);
    s.acknowledge(start + 21 * min);
    s.tick(start + 26 * min);
    s.acknowledge(start + 26 * min);
    s.start_interrupt(start + 36 * min);
    s.end_interrupt(start + 39 * min);

    match mode {
        "home" => {
            state.last_session = Some(s.finish(now));
            return;
        }
        "waiting" | "compact" => {
            s.request_break(BreakKind::Short, &state.config, now - 72_000);
        }
        "break-ready" => {
            s.request_break(BreakKind::Short, &state.config, now - 3 * min);
            s.tick(now);
        }
        "break" | "break-done" => {
            let at = now - if mode == "break" { 115_000 } else { 5 * min };
            s.request_break(BreakKind::Short, &state.config, at);
            s.skip_wait(at);
            s.tick(now);
        }
        "interrupted" => s.start_interrupt(now - 94_000),
        _ => {}
    }
    state.active_session = Some(s);
}

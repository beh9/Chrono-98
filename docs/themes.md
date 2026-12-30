# Writing a theme

A theme borrows a [`View`](../src/view.rs) for one frame. It draws controls and returns an optional [`Action`](../src/controller.rs). The same call works for a button in the full window and a button in the pinned HUD.

```rust
fn timer_controls(ui: &mut egui::Ui, view: View<'_>) -> Option<Action> {
    let compact = matches!(view.mode, Mode::Pinned);
    let mut selected = None;
    ui.label(view.state.timer(view.now_ms));
    for &action in view.state.controls() {
        let label = view.control_label(action, compact);
        if ui.button(label).clicked() {
            selected = Some(action);
        }
    }
    selected
}
```

## Ownership

- [`model.rs`](../src/model.rs) owns session segments, deadlines, interruption bookkeeping, reports and stored settings.
- [`controller.rs`](../src/controller.rs) defines available timer actions for each phase. `dispatch` validates them and returns an `Effect`. `tick` advances deadlines and signals an alarm once. Both accept an explicit time in milliseconds and work without egui.
- [`app.rs`](../src/app.rs) applies effects such as audio, clipboard writes, file operations, window transitions and saves. Keyboard shortcuts go through the same actions as buttons.
- [`view.rs`](../src/view.rs) selects the renderer and palette. Use `view.config` for appearance because it reflects unsaved settings. The immutable `view.state` continues to track the real session. Use `report()`, `timer(now_ms)` and `progress(now_ms)` for display values.
- [`settings.rs`](../src/settings.rs) owns a draft. A theme can edit its part of that draft. Save, cancel, import and sound preview are commands handled by the host.

For example, pressing the short break button emits `Action::Request(BreakKind::Short)`. The controller decides whether to queue a wait or raise an immediate alert. When the alert is acknowledged, the controller starts the previously requested break and tells the host to silence the alarm. A renderer never decrements a counter or starts audio.

## Animate a theme

[Ruthless.com’s display](../src/ruthless/display.rs) retains the outgoing text, colour, progress and artwork in egui’s temporary context data. The new and old readouts draw into complementary clips for 460 ms. In the pinned layout the sweep covers only the status and digits. The toolbar, news thumbnail and progress track show the current state immediately. Controls always use the live controller, so a second button press can change the state before the sweep finishes. Ordinary timer ticks leave the artwork alone.

Keep native resizing in the host. `Mode::Transition` supplies the direction, progress and both window sizes in logical points. [Ruthless.com](../src/ruthless/console.rs) and [Cyberpunk](../src/cyberpunk/mod.rs) use `Mode::openness` to follow the actual viewport, so reversing direction retraces the same path. Both cancel phase sweeps and use `resize_fade` to fade the controls around a single live clock. Cyberpunk takes the position and clip rectangle from the current layout to account for scrolling. Reserve `view::title_safe_area` for macOS controls, which do not scale with the user’s font zoom. The normal full and pinned layouts must remain usable without any previous animation frame.

## Shared sound library

[Audio assets](../src/game_audio.rs) embed the [Cyberpunk recordings from SoundDB](../assets/cyberpunk/audio/README.md) and the [original Ruthless.com effects](../assets/ruthless/audio/README.md). Both menus use the same list of recordings and imported files. Only Ruthless.com offers `FollowTheme`, which `AppConfig::alert` resolves against the current corporation and break event. Fixed choices stay fixed when the corporation changes.

The host sends the action’s `ClickKind` to the [audio engine](../src/audio.rs) using the active configuration. In Settings the draft selects the click set and volume. The Cyberpunk preview plays Select, Confirm and Back with 300 ms between them. Ruthless.com plays one mouse-up recording with the same gain as a live click. The muted set suppresses button sounds independently of alerts.

Clicks, previews, alarms and clock ticks use separate players. Each embedded alarm repeats a full preview with a gap of 1,250 ms for Cyberpunk recordings and 850 ms for Ruthless.com recordings. The gap follows the recording across themes. Imported clips keep their original looping cadence. Acknowledging a break cancels the alarm independently of the confirmation click.

The [audio worker](../src/audio/worker.rs) checks the default output before playing a sound and every half second during playback. If the device changes or the stream stalls, it rebuilds the players on the current output. It keeps the alarm and clock settings through temporary outages and honours stop commands while disconnected. Seekable previews with a known duration can resume at the elapsed time. Button presses never replay.

Each family stores its own `TickSettings`. The default is Off with a level of 25% of the family volume. The host synchronises the saved choice after timer actions and settings changes. Only `Work` and `Waiting` play the clock. The first stroke aligns with the next change of the displayed second. Each recording includes enough silence to repeat at one-second intervals on the audio device, independent of window repaints. A queued wait cuts off before the zero digit. Preview plays three strokes from the draft while the live tick is silent.

Saved settings are migrated by field. A legacy checkbox maps to its theme’s click set or Muted. Each removed alert maps to its own slot’s default. Changing the list of recordings should preserve old settings files and keep the fallback for missing imports playable.

## Add a family

1. Add a variant to `ThemeFamily`, its name and its entry in `ALL`. Give any additional saved fields a Serde default. Keep shared durations and imported clips in `AppConfig`.
2. Create a module under `src/` and register it in [`main.rs`](../src/main.rs). Implement `palette`, `appearance` and `show(ctx: &egui::Context, view: View<'_>) -> Option<Action>`. See [Ruthless.com](../src/ruthless/mod.rs) and [Cyberpunk](../src/cyberpunk/mod.rs).
3. Route `Palette::for_config`, `View::show` and `settings::appearance` to those functions. Handle `Mode::Full`, `Mode::Pinned` and `Mode::Transition`. During a transition, draw the clock without accepting timer actions. Keep animation and texture caches in the egui context.
4. Share recorded sounds across families. For independent selections, update `alert`, `click_set`, `ticking`, `volume`, `forget_clip`, `reset_selected` and the settings controls. Route any new sound source through [`audio.rs`](../src/audio.rs).
5. Give each button a stable identity. For hand-painted controls, use the action as part of the egui ID. Two different requests can have the same duration. Add click coverage in [`ui_tests.rs`](../src/ui_tests.rs) and a demo in [`demo.rs`](../src/demo.rs).

For a new colour preset or corporation, extend the existing family’s preset list and associated assets. The session controller stays unchanged.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --no-default-features
```

The UI tests run real egui frames with pointer events. They need neither a desktop window nor an audio device. Preview both window sizes on macOS to check AppKit resizing and font rendering.

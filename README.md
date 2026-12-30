# Chrono-98

A native Rust focus timer for macOS. Queue breaks, pause for interruptions and copy a report of your work and break time. Both themes share the same session and a compact always-on-top timer.

Chrono-98 is an unofficial fan project. Its original code is dedicated to the public domain under [the Unlicense](LICENSE). The [game artwork and recordings](THIRD_PARTY.md) have separate terms.

## Build and run

With a current stable Rust toolchain and the macOS command line tools installed, run this from the project root.

```sh
cargo run --locked --release
```

To build and open a locally signed macOS app, run

```sh
./scripts/build_mac_app.sh
open dist/Chrono-98.app
```

The app embeds its images and sounds. Building and running it requires no game installation, Python, FFmpeg or decoder checkout. The packaging script remaps local paths in the executable and checks them before signing. A plain Cargo build can include your account name in compiler-generated paths.

## Choosing a theme

Chrono-98 opens in **Ruthless.com** with **Techno** selected on first launch. Later launches restore your saved theme and corporation.

Choose **Settings → Cyberpunk → Save** to switch to Cyberpunk. Switching back through **Config → Ruthless.com** preselects **Techno** each time. You can choose a different corporation before pressing **Save**.

Pin or expand during a session to keep one live clock on screen as the window changes size. On macOS, **⌘⇧P** can reverse the animation halfway through.

## Sounds in both themes

Open [**Config** in Cyberpunk](docs/cyberpunk-settings.png) or [**Settings** in Ruthless.com](docs/ruthless-settings.png). Choose a theme, try its audio settings with **Preview**, then press **Save**. Each theme remembers its own break alerts, button clicks, tick sound and volume levels.

- **Break start** and **Break end** each offer six [Cyberpunk 2077 recordings](assets/cyberpunk/audio/README.md), all 17 [Ruthless.com recordings](assets/ruthless/audio/README.md), your imported clips and **Muted**. You can use Clockwork in Cyberpunk or Incoming Call in Ruthless.com. **Preview** plays the selected recording once.
- **Button clicks** offers **Cyberpunk**, **Ruthless.com** and **Muted**. Preview plays the three separate Cyberpunk sounds for select, confirm and back, or the single original Ruthless.com mouse click. Muting clicks leaves alerts alone.
- **Seconds tick** is **Off** by default. Choose **Wall clock** or **Clockwork tick** for alternating strokes, or try **Circuit tick**, **Digital pulse**, **Techno tap** or **Brass click**. **Preview** plays three beats. **Tick level** starts at 25% of **Main volume** so you can adjust the clock independently of alerts and clicks.
- **Use Cyberpunk alerts** restores **Incoming Call** for a break reminder and **New Message** for the return to work. The other recordings are **Elevator Chime**, **Hack Complete**, **New Quest** and **Quest Complete**. Each alert has a 1.25-second pause between repeats.
- **Follow corporation** is exclusive to Ruthless.com. It uses the selected corporation’s signature at break start and its warning at break end. You can also set automatic playback separately for each alert.

The clock ticks once a second while you work, including the wait for a queued break. It goes quiet during interruptions, break reminders and breaks. Returning to work restarts it. Stopping the session silences it.

Chrono-98 follows the Mac’s selected sound output. If you disconnect headphones or switch speakers, an active break alert resumes automatically and the clock picks up on the next second.

On upgrade, retired synthesised sounds switch to the corresponding theme defaults. Existing recordings, custom clips and muted choices are preserved. If clicks were enabled, the app selects the matching collection for that theme. If they were disabled, they stay muted.

## Ruthless.com

![Techno during a work session with the city and session report](docs/ruthless-techno.png)

Choose **Clockwork**, **Techno**, **Fire**, **Organic**, **Medieval**, **Industry**, **Evil** or **Start-up**. Each corporation has its own [illustration and emblem](docs/ruthless-mastheads.png), portrait, banner, skyline, headquarters and pair of sound cues. The arrows beside the corporation name and the portraits on the home screen switch corporations immediately and save your choice.

The console uses the original game’s [title card](assets/ruthless/ui/Shell%20main%20logo.png) and [button artwork](assets/ruthless/README.md#controls). Look for the bright button for the main action, dark keys with cream lettering for other actions and a red **Stop** key. Point at a key or focus it with Tab to light it up. The pinned timer uses the same colours and controls.

[Clockwork home screen](docs/ruthless-clockwork.png) · [Ruthless.com settings](docs/ruthless-settings.png) · [Break](docs/ruthless-break.png) · [Interruption](docs/ruthless-interrupted.png)

### Customise the console

- **City upgrades** sets the four milestones for your satellite offices. Type the total minutes worked for each upgrade, using up to two decimal places. For example, `2.5` means 2 minutes 30 seconds. Press Enter or move to the next field to preview the change. Queued waits count as work. Breaks and interruptions do not. The defaults are 5, 10, 15 and 20 minutes. Overlapping times move to keep the upgrades in order.
- **News artwork** shows different illustrations for a break reminder, a running break, a return to work and interruptions during work or a break. Turn it off to keep the skyline. The pinned timer shows a small illustration in the title bar.
- **Animations** controls city lights, office construction and the CRT sweep between states. At each milestone, scaffolding rises around one office. The taller building appears halfway through the 3.5-second sequence, then the scaffolding comes down. With animations off, the upgrade appears immediately. In the pinned window, only the timer sweeps. The toolbar switches artwork immediately. Pinning and expanding keep the clock live as the window resizes on macOS. **CRT scanlines** can be switched separately.

Settings are a live preview until you press **Save**. **Cancel** or Escape discards the draft. The two themes share break durations and the full sound library. **Reset defaults** resets the selected family and shared timers in the draft, retaining the clip library and the other family.

## Use the timer

- Start a new session or resume the last one. Stopped time is excluded from the report.
- Queue a short break (3 minutes of work, then 5 minutes off) or a long break (15 minutes of work, then 30 minutes off). Change the times in settings. A zero wait prompts immediately.
- When the wait expires, confirm to start the full break. At the end, confirm to resume work. Alerts repeat until you acknowledge them. **Skip wait** starts the break immediately.
- **Interrupt** pauses a queued wait or break, preserving the remaining time. The report counts work and break interruptions separately.
- Use **Pin HUD** or **⌘⇧P** to toggle a floating timer. It measures 424 × 140 points at normal zoom and adjusts when you zoom in. On macOS the top-right corner stays in place where space permits. Expanding restores your previous window size. **⌘M** minimises either window. Copy a live or finished report from the expanded view.

![Pinned Medieval countdown with Skip Wait, Cancel, Interrupt, Stop and Expand](docs/ruthless-hud.png)

## Interactive demos

These use sample data. They leave saved preferences, sessions and imported files alone. File imports are disabled in demos.

```sh
cargo run --locked --release -- --demo waiting
cargo run --locked --release -- --demo config
cargo run --locked --release -- --demo ruthless
cargo run --locked --release -- --demo ruthless-clockwork:upgrade
cargo run --locked --release -- --demo ruthless-techno:work
cargo run --locked --release -- --demo ruthless-medieval:compact
cargo run --locked --release -- --demo ruthless-fire:break
cargo run --locked --release -- --demo ruthless-evil:interrupted
cargo run --locked --release -- --demo ruthless-config
```

Use `ruthless-<corporation>:<state>` with a lower-case name, including `start-up`. The `upgrade` demo starts three seconds before construction begins. Shared states include `home-empty`, `home`, `work`, `waiting`, `break-ready`, `break`, `break-done`, `interrupted`, `compact` and `config`. Use a shared state alone to preview Cyberpunk.

## Storage and development

On macOS, `~/Library/Application Support/app.chrono-98/` contains `state.json` and imported audio under `clips/`. The app keeps the last completed session. Closing a running session saves it for later resumption.

On first launch, Chrono-98 copies existing settings, the last session and imported clips into this folder. The original files stay in place. Demo mode skips the import.

Keep the data folder private. Session records contain timestamps, and clip paths can include your account name. Use the [interactive demos](#interactive-demos) for screenshots and bug reports.

See [Writing a theme](docs/themes.md) for the shared controller, renderer interface and [test commands](docs/themes.md#checks).

//! Shared settings dialog. Edits are a preview. The host owns commit, cancellation,
//! file management and the preview/alert audio channels.
use crate::model::{
    AppConfig, ClickSet, Corporation, Cue, CustomClip, CyberSound, GameSound, SoundChoice,
    ThemeFamily, TickSettings, TickSound,
};
use crate::theme::{display_font, heading, Palette};
use crate::{cyberpunk, ruthless};
use egui::{
    vec2, Align, Button, Color32, Context, Id, Layout, Rect, RichText, Sense, Ui, UiBuilder,
};

pub struct Editor {
    pub draft: AppConfig,
    pub error: Option<String>,
}

impl Editor {
    pub fn new(config: &AppConfig) -> Self {
        Self {
            draft: config.clone(),
            error: None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Command {
    /// A selection was applied to the draft without another host command.
    Click,
    Save,
    Cancel,
    Reset,
    Preview(Cue),
    PreviewClicks,
    PreviewTicks,
    StopPreview,
    Play(String),
    Remove(String),
    Import,
}

fn action(ui: &mut Ui, t: &Palette, text: &str, primary: bool, width: f32, retro: bool) -> bool {
    if retro {
        return ui
            .add(ruthless::setting(
                text,
                vec2(width, 32.),
                primary.then_some(t.primary),
            ))
            .clicked();
    }
    let (fg, bg) = if primary {
        (t.primary_fg, t.primary)
    } else {
        (t.text, t.surface_2)
    };
    let label = RichText::new(text).font(display_font(15.)).color(fg);
    ui.add_sized([width, 32.], Button::new(label).fill(bg))
        .clicked()
}

fn tool(ui: &mut Ui, retro: bool, text: &str, width: f32, enabled: bool) -> egui::Response {
    if retro {
        ui.add_enabled(enabled, ruthless::setting(text, vec2(width, 24.), None))
    } else {
        ui.add_enabled(enabled, Button::new(text).min_size(vec2(width, 24.)))
    }
}

pub fn show(ctx: &Context, editor: &mut Editor, t: &Palette) -> Option<Command> {
    let mut result = None;
    let appearance_choices = |c: &AppConfig| {
        let r = &c.ruthless;
        (
            c.family,
            c.theme,
            r.corporation,
            r.scanlines,
            r.motion,
            r.news_art,
        )
    };
    let previous = appearance_choices(&editor.draft);
    let screen = ctx.screen_rect();
    let size = (screen.size() - vec2(30., 44.)).min(vec2(624., 646.));
    let dialog = Rect::from_center_size(screen.center() + vec2(0., 5.), size);
    let popup = ctx.memory(|m| m.any_popup_open());
    egui::Area::new(Id::new("settings"))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .movable(false)
        .default_size(screen.size())
        .show(ctx, |ui| {
            let backdrop = ui.allocate_rect(screen, Sense::click());
            if !popup
                && ((backdrop.clicked()
                    && backdrop
                        .interact_pointer_pos()
                        .is_some_and(|pt| !dialog.contains(pt)))
                    || ctx.input(|i| i.key_pressed(egui::Key::Escape)))
            {
                result = Some(Command::Cancel);
            }
            let p = ui.painter();
            p.rect_filled(screen, 0., Color32::from_black_alpha(176));
            let inner = dialog.shrink(18.);
            let tiny = inner.height() < 160.;
            let retro = editor.draft.family == ThemeFamily::Ruthless;
            if retro {
                ruthless::settings_chrome(ui, editor.draft.ruthless.corporation, dialog, t, !tiny);
            } else {
                p.rect(dialog, 0., t.surface, (1.5, t.primary));
                p.rect_stroke(dialog.shrink(4.), 0., (1., t.border));
            }
            let mut content = inner;
            if !tiny {
                let mut top = ui.new_child(UiBuilder::new().max_rect(inner));
                family_tabs(&mut top, t, &mut editor.draft);
                content.min.y += 51.;
                content.max.y -= 46.;
            }
            let mut body = ui.new_child(UiBuilder::new().max_rect(content));
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().interact_size.y = 24.;
                    if tiny {
                        family_tabs(ui, t, &mut editor.draft);
                        ui.add_space(15.);
                    }
                    appearance(ui, &mut editor.draft, t);
                    ui.separator();
                    timers(ui, &mut editor.draft, t);
                    ui.separator();
                    audio(ui, &mut editor.draft, t, &mut result);
                    if let Some(err) = &editor.error {
                        ui.colored_label(t.danger, err);
                    }
                    if tiny {
                        footer(ui, t, &mut result, retro);
                    }
                });
            if !tiny {
                let foot = Rect::from_min_size(
                    inner.left_bottom() - vec2(0., 37.),
                    vec2(inner.width(), 37.),
                );
                footer(
                    &mut ui.new_child(UiBuilder::new().max_rect(foot)),
                    t,
                    &mut result,
                    retro,
                );
            }
        });
    if previous != appearance_choices(&editor.draft) {
        result.get_or_insert(Command::Click);
    }
    result
}

fn family_tabs(ui: &mut Ui, t: &Palette, draft: &mut AppConfig) {
    let retro = draft.family == ThemeFamily::Ruthless;
    if ui.available_width() < 320. {
        egui::ComboBox::from_id_salt("settings_theme")
            .selected_text(draft.family.name())
            .width(ui.available_width())
            .truncate()
            .show_ui(ui, |ui| {
                for choice in ThemeFamily::ALL {
                    if ui
                        .selectable_label(choice == draft.family, choice.name())
                        .clicked()
                    {
                        draft.select_family(choice);
                    }
                }
            });
        return;
    }
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if retro { "Settings" } else { "SETTINGS" })
                .font(if retro {
                    ruthless::condensed(26.)
                } else {
                    display_font(22.)
                })
                .color(t.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let count = ThemeFamily::ALL.len() as f32;
            let w = ((ui.available_width() + 8.) / count - 8.).min(136.);
            for candidate in ThemeFamily::ALL.into_iter().rev() {
                if action(ui, t, candidate.name(), candidate == draft.family, w, retro) {
                    draft.select_family(candidate);
                }
            }
        });
    });
}

fn footer(ui: &mut Ui, t: &Palette, result: &mut Option<Command>, retro: bool) {
    ui.horizontal(|ui| {
        let w = ui.available_width();
        let reset = if w < 260. {
            ui.spacing_mut().item_spacing.x = 3.;
            "Reset"
        } else {
            "Reset defaults"
        };
        if action(ui, t, reset, false, (w * 0.32).min(135.), retro) {
            *result = Some(Command::Reset);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if action(ui, t, "Save", true, (w * 0.27).min(120.), retro) {
                *result = Some(Command::Save);
            }
            let cancel = if retro && w < 180. {
                w * 0.34
            } else {
                (w * 0.26).min(100.)
            };
            if action(ui, t, "Cancel", false, cancel, retro) {
                *result = Some(Command::Cancel);
            }
        });
    });
}

fn appearance(ui: &mut Ui, config: &mut AppConfig, t: &Palette) {
    match config.family {
        ThemeFamily::Cyberpunk => cyberpunk::appearance(ui, &mut config.theme, t),
        ThemeFamily::Ruthless => ruthless::appearance(ui, &mut config.ruthless, t),
    }
}

fn timers(ui: &mut Ui, c: &mut AppConfig, t: &Palette) {
    ui.horizontal_wrapped(|ui| {
        heading(ui, "BREAK TIMERS", t);
        ui.label(RichText::new("In minutes, shared across themes").color(t.text_muted));
    });
    ui.add_space(4.);
    let width = ui.available_width();
    // A five-column grid would also push the audio controls below it
    // outside the scroll area at high zoom.
    let stacked = width < 258.;
    egui::Grid::new(("durations", stacked))
        .num_columns(if stacked { 2 } else { 5 })
        .spacing([if width < 440. { 10. } else { 22. }, 6.])
        .show(ui, |ui| {
            for (name, wait, brk, limit, speed) in [
                (
                    "Short",
                    &mut c.short_wait_min,
                    &mut c.short_break_min,
                    120.,
                    0.1,
                ),
                (
                    "Long",
                    &mut c.long_wait_min,
                    &mut c.long_break_min,
                    180.,
                    0.5,
                ),
            ] {
                ui.spacing_mut().interact_size.x = ((width - 265.) / 2.).clamp(38., 118.);
                if stacked {
                    ui.strong(format!("{name} wait"));
                } else {
                    ui.strong(name);
                    ui.label("Wait");
                }
                ui.add(
                    egui::DragValue::new(wait)
                        .range(0.0..=limit)
                        .speed(speed)
                        .max_decimals(2),
                );
                if stacked {
                    ui.end_row();
                    ui.strong(format!("{name} break"));
                } else {
                    ui.label("Duration");
                }
                ui.add(
                    egui::DragValue::new(brk)
                        .range(0.05..=limit)
                        .speed(speed)
                        .max_decimals(2),
                );
                ui.end_row();
            }
        });
}

fn audio(ui: &mut Ui, c: &mut AppConfig, t: &Palette, result: &mut Option<Command>) {
    let retro = c.family == ThemeFamily::Ruthless;
    let click_preview = (c.click_set() != ClickSet::Muted).then_some(Command::PreviewClicks);
    let tick_preview = c.tick_playback().map(|_| Command::PreviewTicks);
    let (start, end, clicks, ticking, volume) = if retro {
        (
            &mut c.ruthless.sound_start,
            &mut c.ruthless.sound_end,
            &mut c.ruthless.clicks,
            &mut c.ruthless.ticking,
            &mut c.ruthless.volume,
        )
    } else {
        (
            &mut c.sound_start,
            &mut c.sound_end,
            &mut c.cyberpunk_clicks,
            &mut c.cyberpunk_ticking,
            &mut c.volume,
        )
    };
    ui.horizontal_wrapped(|ui| {
        heading(ui, &format!("{} AUDIO", c.family.name()), t);
        ui.label(RichText::new("Alerts repeat until acknowledged").color(t.text_muted));
        let (label, default_start, default_end) = if retro {
            (
                "Follow corporation",
                SoundChoice::FollowTheme,
                SoundChoice::FollowTheme,
            )
        } else {
            (
                "Use Cyberpunk alerts",
                SoundChoice::CYBER_START,
                SoundChoice::CYBER_END,
            )
        };
        if tool(
            ui,
            retro,
            label,
            0.,
            *start != default_start || *end != default_end,
        )
        .on_hover_text("Restore both break alerts for this theme")
        .clicked()
        {
            *start = default_start;
            *end = default_end;
            *result = Some(Command::Click);
        }
    });
    if !cfg!(feature = "audio") {
        ui.colored_label(t.wait, "Audio playback is disabled in this build.");
    }
    ui.add_space(3.);
    for (cue, title, slot) in [
        (Cue::Start, "Break start", start),
        (Cue::End, "Break end", end),
    ] {
        let preview = (*slot != SoundChoice::Muted).then_some(Command::Preview(cue));
        audio_row(ui, retro, title, preview, result, |ui| {
            let current = if *slot == SoundChoice::FollowTheme {
                let name = c.ruthless.corporation.name();
                let kind = if cue == Cue::Start {
                    "signature"
                } else {
                    "warning"
                };
                let auto = if ui.available_width() < 220. {
                    "Auto"
                } else {
                    "Automatic"
                };
                format!("{auto}  •  {name} {kind}")
            } else {
                slot.display_label(&c.custom_clips)
            };
            // egui remembers the popup size and scroll offset. Ruthless.com has
            // an extra automatic row, so give each theme its own menu state.
            sound_menu(ui, (title, retro), &current, slot, |ui, slot| {
                sound_options(ui, slot, &c.custom_clips, retro, t);
            })
        });
    }
    audio_row(ui, retro, "Button clicks", click_preview, result, |ui| {
        sound_menu(ui, "Button clicks", clicks.label(), clicks, |ui, clicks| {
            for set in ClickSet::ALL {
                ui.selectable_value(clicks, set, set.label());
            }
        })
    });
    audio_row(ui, retro, "Seconds tick", tick_preview, result, |ui| {
        tick_controls(ui, ticking, t)
    });
    audio_row(
        ui,
        retro,
        if ui.available_width() < 180. {
            "Volume"
        } else {
            "Main volume"
        },
        Some(Command::StopPreview),
        result,
        |ui| {
            volume_slider(ui, volume);
            false
        },
    );
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        heading(ui, "CUSTOM CLIPS", t);
        if ui.available_size_before_wrap().x < 100. {
            ui.end_row();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if tool(
                ui,
                retro,
                "Add audio file…",
                0.,
                cfg!(feature = "file-dialog"),
            )
            .clicked()
            {
                *result = Some(Command::Import);
            }
        });
    });
    if c.custom_clips.is_empty() {
        ui.label(
            RichText::new(
                "WAV, MP3, Ogg, FLAC or M4A. Imported clips are available in both themes.",
            )
            .color(t.text_muted),
        );
    }
    for clip in &c.custom_clips {
        ui.horizontal_wrapped(|ui| {
            let width = ui.available_width();
            ui.add_sized(
                [if width < 210. { width } else { width - 138. }, 21.],
                egui::Label::new(&clip.name).truncate(),
            );
            if tool(ui, retro, "Play", 0., cfg!(feature = "audio")).clicked() {
                *result = Some(Command::Play(clip.id.clone()));
            }
            if tool(ui, retro, "Remove", 0., true).clicked() {
                *result = Some(Command::Remove(clip.id.clone()));
            }
        });
    }
}

fn tick_controls(ui: &mut Ui, tick: &mut TickSettings, t: &Palette) -> bool {
    let picker = |ui: &mut Ui, sound: &mut TickSound| {
        sound_menu(ui, "Seconds tick", sound.label(), sound, |ui, slot| {
            ui.spacing_mut().interact_size.y = 20.;
            ui.spacing_mut().item_spacing.y = 2.;
            ui.colored_label(t.text_muted, "While working or waiting for a break");
            ui.selectable_value(slot, TickSound::Off, "Off");
            for (family, sounds) in [
                (ThemeFamily::Cyberpunk, TickSound::CYBERPUNK),
                (ThemeFamily::Ruthless, TickSound::RUTHLESS),
            ] {
                ui.separator();
                heading(ui, family.name(), t);
                for sound in sounds {
                    ui.selectable_value(slot, sound, sound.label());
                }
            }
        })
    };
    let mut level = |ui: &mut Ui| {
        ui.label("Tick level")
            .on_hover_text("Percentage of the main volume");
        volume_slider(ui, &mut tick.volume);
    };
    let width = ui.available_width();
    if width >= 310. {
        ui.horizontal(|ui| {
            let changed = ui
                .allocate_ui_with_layout(
                    vec2(width * 0.45, 24.),
                    Layout::top_down(Align::LEFT),
                    |ui| picker(ui, &mut tick.sound),
                )
                .inner;
            ui.add_enabled_ui(tick.sound != TickSound::Off, level);
            changed
        })
        .inner
    } else {
        let changed = picker(ui, &mut tick.sound);
        if tick.sound != TickSound::Off {
            if width < 190. {
                level(ui);
            } else {
                ui.horizontal(level);
            }
        }
        changed
    }
}

fn volume_slider(ui: &mut Ui, volume: &mut f32) {
    ui.spacing_mut().interact_size.x = 48.;
    ui.spacing_mut().slider_width =
        (ui.available_width() - ui.spacing().interact_size.x - ui.spacing().item_spacing.x)
            .max(58.);
    ui.add(
        egui::Slider::new(volume, 0.0..=1.0)
            .custom_formatter(|v, _| format!("{}%", (v * 100.).round() as u32))
            .custom_parser(|s| {
                s.trim()
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .ok()
                    .map(|p| p / 100.)
            }),
    );
}

/// Reserve space for the action even with a long clip name. At high zoom,
/// move the action beside the label so the picker gets the entire next line.
fn audio_row(
    ui: &mut Ui,
    retro: bool,
    title: &str,
    preview: Option<Command>,
    result: &mut Option<Command>,
    control: impl FnOnce(&mut Ui) -> bool,
) {
    let button = if preview == Some(Command::StopPreview) {
        "Stop preview"
    } else {
        "Preview"
    };
    let button_width = if ui.available_width() < 180. { 0. } else { 86. };
    let action = |ui: &mut Ui| {
        tool(
            ui,
            retro,
            button,
            button_width,
            cfg!(feature = "audio") && preview.is_some(),
        )
        .clicked()
    };
    let (changed, clicked) = if ui.available_width() < 305. {
        let clicked = ui
            .horizontal(|ui| {
                ui.label(title);
                ui.with_layout(Layout::right_to_left(Align::Center), action)
                    .inner
            })
            .inner;
        (ui.scope(control).inner, clicked)
    } else {
        ui.horizontal(|ui| {
            ui.add_sized([78., 24.], egui::Label::new(title).halign(Align::LEFT));
            let width = ui.available_width() - ui.spacing().item_spacing.x - button_width;
            let changed = ui
                .allocate_ui_with_layout(vec2(width, 24.), Layout::top_down(Align::LEFT), control)
                .inner;
            (changed, action(ui))
        })
        .inner
    };
    if clicked {
        *result = preview;
    } else if changed {
        *result = Some(Command::Click);
    }
}

fn sound_menu<T: Clone + Eq>(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    current: &str,
    slot: &mut T,
    options: impl FnOnce(&mut Ui, &mut T),
) -> bool {
    let above = ui.next_widget_position().y;
    let below = ui.ctx().screen_rect().height() - above - ui.spacing().interact_size.y;
    let menu = egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(ui.available_width())
        .height((above.max(below) - 28.).clamp(72., 420.))
        .truncate()
        .show_ui(ui, |ui| {
            let before = slot.clone();
            options(ui, slot);
            before != *slot
        });
    menu.response.on_hover_text(current).clicked() || menu.inner == Some(true)
}

fn sound_options(
    ui: &mut Ui,
    slot: &mut SoundChoice,
    clips: &[CustomClip],
    retro: bool,
    t: &Palette,
) {
    // Keep signatures and warnings side by side, with both banks visible
    // in a normal window. Only the automatic choice depends on the theme.
    ui.set_min_width((ui.ctx().screen_rect().width() - 42.).min(340.));
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    ui.spacing_mut().interact_size.y = 20.;
    ui.spacing_mut().item_spacing.y = 2.;
    ui.selectable_value(slot, SoundChoice::Muted, "Muted");
    if retro {
        ui.selectable_value(
            slot,
            SoundChoice::FollowTheme,
            "Automatic • Follow corporation",
        );
    }
    ui.separator();
    heading(ui, ThemeFamily::Cyberpunk.name(), t);
    let columns = if ui.available_width() >= 272. { 2 } else { 1 };
    ui.columns(columns, |cols| {
        for (i, sound) in CyberSound::ALL.into_iter().enumerate() {
            cols[i % columns].selectable_value(slot, SoundChoice::Cyber(sound), sound.label());
        }
    });
    ui.separator();
    heading(ui, ThemeFamily::Ruthless.name(), t);
    ui.columns(columns, |cols| {
        for c in Corporation::ALL {
            for (i, sound) in [GameSound::Signature(c), GameSound::Warning(c)]
                .into_iter()
                .enumerate()
            {
                cols[i % columns].selectable_value(slot, SoundChoice::Game(sound), sound.label());
            }
        }
        cols[0].selectable_value(
            slot,
            SoundChoice::Game(GameSound::Title),
            GameSound::Title.label(),
        );
    });
    if !clips.is_empty() {
        ui.separator();
        heading(ui, "CUSTOM CLIPS", t);
        for clip in clips {
            ui.selectable_value(slot, SoundChoice::Custom(clip.id.clone()), &clip.name)
                .on_hover_text(&clip.name);
        }
    }
}

use super::controls::{self, Key, Keys};
use super::display::{phase, Display};
use super::widgets::{digits, gradient, lamp, shadow_text};
use super::{art, city, condensed, label, mix, picker, rgb, small, with_alpha, Color, Skin};
use crate::chart::draw_work_break_chart;
use crate::controller::Action;
use crate::model::{
    format_clock, format_hms, format_minutes_label, BreakKind, SessionPhase, SessionRecord,
};
use crate::theme::mono_font;
use crate::view::{ease, resize_fade, title_safe_area, Mode, View};
use crate::APP_NAME;
use egui::{pos2, vec2, Align2, Painter, Rect, Sense, Ui, Vec2, ViewportCommand};

fn drag(ui: &Ui, rect: Rect, mode: Mode) {
    if matches!(mode, Mode::Transition { .. }) {
        return;
    }
    if ui
        .interact(rect, ui.id().with("drag"), Sense::drag())
        .drag_started()
    {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

fn background(p: &Painter, r: Rect) {
    let bg = art(
        p.ctx(),
        "shell",
        include_bytes!("../../assets/ruthless/ui/Shell bkgd.png"),
    );
    p.image(
        bg,
        r,
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color::from_gray(233),
    );
    p.rect_filled(r, 0., with_alpha(rgb(0x111013), 44));
}

// Use the same layout for the settled console and both ends of a resize.
const STACKED_WIDTH: f32 = 842.;

fn desk_size(content: Vec2) -> Vec2 {
    let height = if content.x < STACKED_WIDTH {
        1120.
    } else {
        content.y.max(602.)
    };
    vec2(content.x, height)
}

fn panels(r: Rect) -> (Rect, Rect, Rect) {
    let mast = Rect::from_min_size(r.min, vec2(r.width(), 78.));
    let top = mast.bottom() + 13.;
    let end = r.bottom() - 42.;
    let (clock, report) = if r.width() < STACKED_WIDTH {
        let left = r.left() + 9.;
        let right = r.right() - 9.;
        (
            Rect::from_min_max(pos2(left, top), pos2(right, top + 470.)),
            Rect::from_min_max(pos2(left, top + 481.), pos2(right, end)),
        )
    } else {
        let split = (r.width() * 0.55).floor() + r.left();
        (
            Rect::from_min_max(pos2(r.left() + 15., top), pos2(split - 10., end)),
            Rect::from_min_max(pos2(split + 10., top), pos2(r.right() - 15., end)),
        )
    };
    (mast, clock, report)
}

pub(super) fn full(ui: &mut Ui, v: View<'_>, skin: &Skin, time: f32) -> Option<Action> {
    let screen = ui.max_rect();
    let t = v.palette;
    let p = ui.painter();
    background(p, screen);
    let safe = title_safe_area(p.ctx());
    let (header, content) = screen.split_top_bottom_at_y(screen.top() + safe.y);
    drag(ui, header, v.mode);
    gradient(p, header, t.border, rgb(0x17181b));
    p.hline(
        header.x_range(),
        header.bottom() - 1.,
        (1., t.border_bright),
    );
    let title = if header.width() - 2. * safe.x >= 200. {
        format!("{APP_NAME}     •     FOCUS TIMER")
    } else {
        APP_NAME.to_owned()
    };
    shadow_text(
        p,
        header.center(),
        Align2::CENTER_CENTER,
        &title,
        small(13.),
        t.text,
    );
    if header.width() > 560. {
        shadow_text(
            p,
            header.right_center() - vec2(14., 0.),
            Align2::RIGHT_CENTER,
            &format_clock(v.now_ms),
            mono_font(12.),
            t.text,
        );
    }
    let mut result = None;
    let stats = v.state.report().map(|s| s.compute_stats(v.now_ms));
    let work_ms = stats.as_ref().map_or(0, |s| s.work_ms);
    let readout = Display::new(p.ctx(), v, work_ms);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            let size = desk_size(vec2(ui.available_width(), content.height()));
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            let (mast, clock, report) = panels(r);
            result = header_bar(ui, v, skin, mast);
            let p = ui.painter();
            panel(p, clock, v);
            panel(p, report, v);
            let keys = clock_panel(p, v, clock, time, &readout);
            let action = controls::group(ui, |group| {
                group.frame(clock, t.primary);
                group.frame(report, t.primary);
                let choice = buttons(group, v, keys, false);
                if stats.is_some() && copy_button(group, v, report) {
                    return Some(Action::CopyReport);
                }
                choice
            });
            result = action.or(result);
            if let (Some(record), Some(stats)) = (v.state.report(), stats) {
                report_panel(ui, v, skin, report, record, stats);
            } else {
                let title = panel_title(report);
                shadow_text(
                    ui.painter(),
                    title.left_center() + vec2(14., 0.),
                    Align2::LEFT_CENTER,
                    "Choose a corporation",
                    condensed((title.width() * 0.115).min(25.)),
                    t.text,
                );
                let bounds = Rect::from_min_max(
                    title.left_bottom() + vec2(10., 11.),
                    report.max - vec2(14., 14.),
                );
                if let Some(c) = picker(ui, bounds, skin.id, false) {
                    result = Some(Action::Select(c));
                }
            }
            let bottom = Rect::from_min_max(pos2(r.left(), report.bottom() + 12.), r.max);
            let p = ui.painter();
            gradient(p, bottom, t.surface_2, t.surface_deep);
            p.hline(bottom.x_range(), bottom.top(), (1., t.border_bright));
            let c = v.config;
            let timing = |wait, brk| {
                format!(
                    "{} wait  /  {} break",
                    format_minutes_label(wait),
                    format_minutes_label(brk)
                )
            };
            let next;
            let msg = match v.state.phase() {
                SessionPhase::Idle if v.state.last_session.is_some() => "Session saved",
                SessionPhase::Idle => "Ready to start",
                SessionPhase::Work => {
                    if let Some(label) = readout.pending_upgrade() {
                        label
                    } else if let Some(ms) = city::next_upgrade(work_ms, c.ruthless.upgrade_ms()) {
                        next = format!(
                            "Office upgrade in {}",
                            crate::model::format_ms_countdown(ms)
                        );
                        &next
                    } else {
                        "All offices upgraded"
                    }
                }
                SessionPhase::Waiting => "Working until break",
                SessionPhase::Break => "Break in progress",
                SessionPhase::BreakReady | SessionPhase::BreakDone => "Awaiting confirmation",
                SessionPhase::Interrupted => "Timer paused",
            };
            lamp(p, bottom.left_center() + vec2(21., 0.), phase(v).1, true);
            p.text(
                bottom.left_center() + vec2(35., 0.),
                Align2::LEFT_CENTER,
                msg,
                label(12.),
                t.text,
            );
            if bottom.width() >= 752. {
                for (x, name, wait, brk) in [
                    (486., "SHORT", c.short_wait_min, c.short_break_min),
                    (240., "LONG", c.long_wait_min, c.long_break_min),
                ] {
                    let pt = bottom.right_center() - vec2(x, 0.);
                    p.text(pt, Align2::LEFT_CENTER, name, small(12.), t.primary);
                    p.text(
                        pt + vec2(48., 0.),
                        Align2::LEFT_CENTER,
                        timing(wait, brk),
                        mono_font(11.),
                        t.text,
                    );
                }
            }
        });
    result
}

fn header_bar(ui: &mut Ui, v: View<'_>, skin: &Skin, r: Rect) -> Option<Action> {
    let p = ui.painter();
    let mut result = None;
    let narrow = r.width() < 760.;
    // At high zoom the window can be less than 400 logical points wide.
    let stack_keys = r.width() < 388.;
    let key_width = if narrow { 76. } else { 108. };
    let controls = if stack_keys {
        key_width
    } else {
        2. * key_width + 8.
    };
    let margin = if stack_keys { 8. } else { 14. };
    let width = if narrow {
        (r.width() - controls - 2. * margin).clamp(0., 320.)
    } else {
        (r.width() * 0.30).min(344.)
    };
    let mast = Rect::from_min_size(r.min, vec2(width, r.height()));
    skin.banner(p, r, 255);
    p.rect_filled(r, 0., Color::from_black_alpha(73));
    skin.masthead(p, mast);
    p.vline(mast.right(), mast.y_range(), (1., v.palette.border_bright));
    p.hline(r.x_range(), r.bottom() - 1., (1., v.palette.border_bright));
    let pos = r.right_center() - vec2(controls + margin, 0.);
    let plate = (!narrow).then(|| {
        let center = pos2((mast.right() + pos.x) / 2., r.center().y);
        let w = (pos.x - mast.right() - 26.).min(296.);
        let plate = Rect::from_center_size(center, vec2(w, 60.));
        p.rect(
            plate,
            0.,
            v.palette.surface_deep,
            (1., mix(skin.accent, Color::BLACK, 0.42)),
        );
        p.rect_stroke(plate.shrink(3.), 0., (1., v.palette.border));
        plate
    });
    let behind_labels = p.add(egui::Shape::Noop);
    let mut shell = controls::shell(p);
    for (i, a) in [Action::TogglePin, Action::Settings]
        .into_iter()
        .enumerate()
    {
        let button_rect = if stack_keys {
            Rect::from_center_size(
                pos + vec2(key_width * 0.5, (i as f32 - 0.5) * 36.),
                vec2(key_width, 32.),
            )
        } else {
            Rect::from_center_size(
                pos + vec2(key_width * 0.5 + (key_width + 8.) * i as f32, 0.),
                vec2(key_width, 36.),
            )
        };
        let resp = controls::menu(
            &mut shell,
            ui,
            button_rect,
            a,
            &v.control_label(a, false),
            skin.accent,
        );
        if resp.clicked() {
            result = Some(a);
        }
        if a == Action::TogglePin {
            resp.on_hover_text("Keep a compact timer on top  (⌘⇧P)");
        }
    }
    if let Some(plate) = plate {
        let center = plate.center();
        let w = plate.width();
        let at = if w >= 245. {
            controls::emblem(
                &mut shell,
                Rect::from_center_size(center - vec2(58., 0.), Vec2::splat(44.)),
                skin.id,
            );
            center + vec2(24., 0.)
        } else {
            center
        };
        shadow_text(
            p,
            at - vec2(0., 15.),
            Align2::CENTER_CENTER,
            "CORPORATION",
            small(12.),
            v.palette.text_muted,
        );
        shadow_text(
            p,
            at + vec2(0., 8.),
            Align2::CENTER_CENTER,
            skin.id.name(),
            condensed(26.),
            skin.accent,
        );
        for sign in [-1, 1] {
            let rect = Rect::from_center_size(
                center + vec2(sign as f32 * (w * 0.5 - 24.), 0.),
                vec2(31., 37.),
            );
            let dest = skin.id.cycle(sign);
            let select = Action::Select(dest);
            if controls::arrow(&mut shell, ui, rect, dest, sign < 0, skin.accent)
                .on_hover_text(dest.name())
                .clicked()
            {
                result = Some(select);
            }
        }
    }
    p.set(behind_labels, shell);
    result
}

fn panel_title(r: Rect) -> Rect {
    Rect::from_min_size(r.min + vec2(4., 4.), vec2(r.width() - 8., 42.))
}

/// The inner rim frames both the session clock and the desk to its right.
fn panel(p: &Painter, r: Rect, v: View<'_>) {
    let t = v.palette;
    p.rect_filled(r, 0., with_alpha(t.surface_deep, 206));
    let top = panel_title(r);
    p.rect_filled(top, 0., with_alpha(t.surface_2, 100));
    p.hline(top.x_range(), top.bottom(), (1., t.border_bright));
}

fn clock_parts(r: Rect) -> (Rect, Rect) {
    let controls_height = if r.height() < 490. { 96. } else { 110. };
    let keys = Rect::from_min_max(
        pos2(r.left() + 13., r.bottom() - controls_height - 13.),
        r.max - vec2(13., 13.),
    );
    let glass = Rect::from_min_max(
        panel_title(r).left_bottom() + vec2(8., 9.),
        pos2(keys.right() + 1., keys.top() - 10.),
    );
    (glass, keys)
}

fn clock_panel(p: &Painter, v: View<'_>, r: Rect, time: f32, readout: &Display) -> Rect {
    let t = v.palette;
    readout.title(p, panel_title(r), t.text);
    let (glass, keys) = clock_parts(r);
    p.rect(glass, 0., Color::BLACK, (1., t.border_bright));
    let screen = glass.shrink(3.);
    readout.full(p, screen, v, time);
    keys
}

fn buttons(group: &mut Keys<'_>, v: View<'_>, r: Rect, compact: bool) -> Option<Action> {
    let actions = v.state.controls();
    if compact {
        return button_row(group, v, r, actions, true);
    }
    if actions.len() <= 2 {
        let row = Rect::from_center_size(r.center(), vec2(r.width(), r.height().min(74.)));
        return button_row(group, v, row, actions, false);
    }
    // Give the primary controls more space and group Interrupt and Stop below.
    let (primary, secondary) = actions.split_at(actions.len() - 2);
    let (mut top, bottom) = r.split_top_bottom_at_y(r.bottom() - r.height() * 0.37);
    top.max.y -= 8.;
    let first = button_row(group, v, top, primary, false);
    let second = button_row(group, v, bottom, secondary, false);
    first.or(second)
}

fn button_row(
    group: &mut Keys<'_>,
    v: View<'_>,
    row: Rect,
    actions: &[Action],
    compact: bool,
) -> Option<Action> {
    let mut choice = None;
    let gap = if compact { 5. } else { 8. };
    let pitch = (row.width() + gap) / actions.len() as f32;
    for (index, &action) in actions.iter().enumerate() {
        let rect = Rect::from_min_size(
            row.min + vec2(index as f32 * pitch, 0.),
            vec2(pitch - gap, row.height()),
        );
        let caption = v.control_label(action, compact || rect.width() < 115.);
        let hint = match action {
            Action::Request(kind) if !compact => {
                let wait = match kind {
                    BreakKind::Short => v.config.short_wait_min,
                    BreakKind::Long => v.config.long_wait_min,
                };
                Some(if wait == 0. {
                    "No wait".to_string()
                } else {
                    format!("After {} wait", format_minutes_label(wait))
                })
            }
            _ => None,
        };
        let key = match action {
            Action::Stop => Key::Stop,
            Action::Acknowledge => Key::Primary(phase(v).1),
            Action::Interrupt => Key::Plain,
            _ if index == 0 => Key::Primary(v.palette.primary),
            _ => Key::Plain,
        };
        if group
            .button(rect, action, &caption, hint.as_deref(), key, compact)
            .clicked()
        {
            choice = Some(action);
        }
    }
    choice
}

fn copy_button(group: &mut Keys<'_>, v: View<'_>, r: Rect) -> bool {
    let title = panel_title(r);
    let stacked = r.width() < 300.;
    let (inset, width) = if stacked { (58., 92.) } else { (86., 112.) };
    let copy = Rect::from_center_size(title.right_center() - vec2(inset, 0.), vec2(width, 28.));
    group
        .button(
            copy,
            Action::CopyReport,
            &v.control_label(Action::CopyReport, false),
            None,
            Key::Plain,
            true,
        )
        .clicked()
}

fn report_panel(
    ui: &mut Ui,
    v: View<'_>,
    skin: &Skin,
    r: Rect,
    record: &SessionRecord,
    stats: crate::model::SessionStats,
) {
    let t = v.palette;
    let p = ui.painter();
    let title = panel_title(r);
    // At high zoom a report can be only 182 points wide. Keep the
    // copy target and move the figures below the labels where necessary.
    let stacked = r.width() < 300.;
    let heading = if title.width() < 245. {
        "Report"
    } else if record.ended_at_ms.is_some() {
        "Last session"
    } else {
        "Session report"
    };
    shadow_text(
        p,
        title.left_center() + vec2(13., 0.),
        Align2::LEFT_CENTER,
        heading,
        condensed(if stacked { 21. } else { 25. }),
        t.text,
    );
    let x = r.left() + 15.;
    let right = r.right() - 15.;
    let y = title.bottom() + 11.;
    let overview = Rect::from_min_size(pos2(x, y), vec2(right - x, 81.));
    p.rect(overview, 0., t.surface_deep, (1., t.border_bright));
    let tiny = overview.width() < 210.;
    skin.banner(p, overview.shrink(2.), if tiny { 54 } else { 98 });
    let start = if overview.width() >= 238. {
        let avatar_w = (overview.width() - 190.).min(83.);
        let avatar = Rect::from_min_size(overview.min + vec2(3., 3.), vec2(avatar_w, 75.));
        skin.portrait(p, avatar);
        p.vline(avatar.right(), avatar.y_range(), (1., t.border_bright));
        avatar.right() + if stacked { 8. } else { 15. }
    } else {
        overview.left() + 8.
    };
    let end = overview.right() - if stacked { 8. } else { 12. };
    let value_size = ((end - start) / 9.15).min(23.);
    let middle = overview.center().y;
    let stamp = match record.ended_at_ms {
        Some(ms) => format!(
            "{} – {}",
            format_clock(record.started_at_ms),
            format_clock(ms)
        ),
        None => format!("Since {}", format_clock(record.started_at_ms)),
    };
    for (x, align, head, value, col) in [
        (
            start,
            Align2::LEFT_CENTER,
            stamp,
            format_hms(stats.total_ms),
            t.text,
        ),
        (
            end,
            Align2::RIGHT_CENTER,
            "WORK SHARE".into(),
            format!("{:.1}%", stats.work_pct),
            t.primary,
        ),
    ] {
        shadow_text(
            p,
            pos2(x, middle - 17.),
            align,
            &head.to_uppercase(),
            small(if stacked { 11. } else { 13. }),
            t.text,
        );
        shadow_text(
            p,
            pos2(x, middle + 8.),
            align,
            &value,
            mono_font(value_size),
            col,
        );
    }
    let track = Rect::from_min_max(
        pos2(start, overview.bottom() - 13.),
        pos2(end, overview.bottom() - 9.),
    );
    p.rect_filled(track, 0., t.border);
    p.rect_filled(
        Rect::from_min_size(
            track.min,
            vec2(track.width() * stats.work_pct as f32 / 100., 4.),
        ),
        0.,
        t.primary,
    );
    let row_h = ((r.height() - 340.) / 4.).clamp(30., 42.);
    let rows = [
        ("Work", stats.work_ms, t.primary),
        ("Break", stats.break_ms, t.secondary),
        ("Work interruptions", stats.work_interrupt_ms, t.danger),
        ("Break interruptions", stats.break_interrupt_ms, t.wait),
    ];
    let base = overview.bottom() + 9.;
    for (i, (title, value, color)) in rows.into_iter().enumerate() {
        let row = Rect::from_min_size(pos2(x, base + i as f32 * row_h), vec2(right - x, row_h));
        let cy = row.center().y;
        if i % 2 == 0 {
            p.rect_filled(row, 0., t.surface_2);
        }
        let dy = if stacked { 8. } else { 0. };
        lamp(p, pos2(x + 13., cy - dy), color, value > 0);
        p.text(
            pos2(x + 27., cy - dy),
            Align2::LEFT_CENTER,
            title,
            if r.width() < 342. {
                small(14.)
            } else {
                label(13.)
            },
            t.text,
        );
        let (time_x, align) = if stacked {
            (x + 27., Align2::LEFT_CENTER)
        } else {
            (
                right - (row.width() - 215.).clamp(61., 102.),
                Align2::RIGHT_CENTER,
            )
        };
        p.text(
            pos2(time_x, cy + dy),
            align,
            format_hms(value),
            mono_font(14.),
            color,
        );
        let share = value as f64 / stats.total_ms.max(1) as f64 * 100.;
        p.text(
            pos2(right - 8., cy + dy),
            Align2::RIGHT_CENTER,
            format!("{share:.1}%"),
            mono_font(12.),
            t.text_muted,
        );
    }
    let meta = base + row_h * 4. + 16.;
    p.text(
        if tiny {
            pos2(r.center().x, meta - 8.)
        } else {
            pos2(x + 3., meta)
        },
        if tiny {
            Align2::CENTER_CENTER
        } else {
            Align2::LEFT_CENTER
        },
        if stacked {
            format!(
                "BREAKS {}   INT. {}",
                stats.breaks_taken, stats.interrupts_taken
            )
        } else {
            format!(
                "BREAKS   {}       INTERRUPTS   {}",
                stats.breaks_taken, stats.interrupts_taken
            )
        },
        small(13.),
        t.text,
    );
    p.text(
        if tiny {
            pos2(r.center().x, meta + 7.)
        } else {
            pos2(right - 5., meta)
        },
        if tiny {
            Align2::CENTER_CENTER
        } else {
            Align2::RIGHT_CENTER
        },
        stats.ratio_label(),
        mono_font(12.),
        t.primary,
    );
    let margin = ((r.width() - 180.) * 0.5).clamp(1., 15.);
    let chart = Rect::from_min_max(
        pos2(r.left() + margin, meta + 16.),
        pos2(r.right() - margin, r.bottom() - 14.),
    );
    let mut graph = ui.new_child(egui::UiBuilder::new().max_rect(chart));
    graph.spacing_mut().item_spacing.y = 0.;
    draw_work_break_chart(&mut graph, t, record, v.now_ms, chart.height() - 18.);
}

fn pinned_lcd(r: Rect, safe: Vec2) -> Rect {
    Rect::from_min_max(r.min + vec2(9., safe.y + 6.), r.max - vec2(9., 49.))
}

pub(super) fn pinned(ui: &mut Ui, v: View<'_>) -> Option<Action> {
    let r = ui.max_rect();
    let p = ui.painter();
    let t = v.palette;
    p.rect(r.shrink(1.), 0., t.surface_deep, (1., t.primary));
    p.rect_stroke(r.shrink(4.), 0., (1., t.border));
    let safe = title_safe_area(p.ctx());
    let top = Rect::from_min_size(r.min + vec2(3., 3.), vec2(r.width() - 6., safe.y - 1.));
    gradient(p, top, t.border, t.surface);
    let banner = Rect::from_min_max(pos2(r.left() + safe.x, top.top()), top.max);
    drag(ui, top, v.mode);
    let lcd = pinned_lcd(r, safe);
    p.rect(lcd, 0., t.surface_deep, (1., t.border_bright));
    Display::new(p.ctx(), v, 0).pinned(p, lcd, banner);
    let expand = Rect::from_center_size(lcd.right_center() - vec2(46., 0.), vec2(78., 30.));
    controls::group(ui, |group| {
        if group
            .button(expand, Action::TogglePin, "Expand", None, Key::Plain, true)
            .clicked()
        {
            return Some(Action::TogglePin);
        }
        let keys = Rect::from_min_max(lcd.left_bottom() + vec2(0., 6.), r.max - vec2(9., 9.));
        buttons(group, v, keys, true)
    })
}

fn resize_clock(r: Rect, safe: Vec2, expanded: Vec2, compact: Vec2, opened: f32) -> Rect {
    let desk = Rect::from_min_size(
        r.min + vec2(0., safe.y),
        desk_size(expanded - vec2(0., safe.y)),
    );
    let (_, clock, _) = panels(desk);
    let (glass, _) = clock_parts(clock);
    let large = Display::full_digits(glass.shrink(3.));
    let small = Display::pinned_digits(pinned_lcd(Rect::from_min_size(r.min, compact), safe));
    let travel = ease(opened);
    let clock = small.lerp_towards(&large, travel);
    // Bring the clock towards the middle while the surrounding panels are gone.
    let offset = (r.center() - clock.center()) * (4. * travel * (1. - travel));
    clock.translate(vec2(offset.x, offset.y * 0.6))
}

/// Fade the controls around a single live clock.
pub(super) fn transition(
    ui: &mut Ui,
    v: View<'_>,
    skin: &Skin,
    expanded: Vec2,
    compact: Vec2,
    time: f32,
) {
    let r = ui.max_rect();
    let opened = v.mode.openness(r.size());
    let digital = resize_clock(r, title_safe_area(ui.ctx()), expanded, compact, opened);
    let fade = if v.config.ruthless.motion {
        resize_fade(opened)
    } else {
        1.
    };
    if fade < 1. {
        if opened < 0.5 {
            pinned(ui, v);
        } else {
            // Keep the report beside the clock until it has faded out.
            let size = r.size().max(vec2(expanded.x.min(STACKED_WIDTH), 0.));
            let mut layout =
                ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(r.min, size)));
            full(&mut layout, v, skin, time);
        }
    } else {
        Display::reset(ui.ctx());
    }
    let p = ui.painter();
    if fade > 0. {
        let opacity = (255. * fade).round() as u8;
        gradient(
            p,
            r,
            with_alpha(v.palette.surface, opacity),
            with_alpha(v.palette.surface_deep, opacity),
        );
        if v.config.ruthless.motion {
            let image = super::texture(p.ctx(), skin.id.name(), skin.banner);
            let uv = super::artwork_uv(r, image.size_vec2(), Vec2::splat(0.5));
            p.image(
                image.id(),
                r,
                uv,
                Color::from_white_alpha((23. * fade) as u8),
            );
        }
    }
    digits(p, digital, &v.state.timer(v.now_ms), phase(v).1);
}

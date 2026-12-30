//! Night City and the five alternate Cyberpunk palettes. This module owns only drawing
//! and animation. It receives a read-only view and reports a single intent per frame.
mod palette;
mod widgets;
pub use palette::palette;
use widgets::{
    cyber_break_card, cyber_button, cyber_kpi_card, cyber_panel_sized, cyber_theme_swatch,
    paint_hud_backdrop,
};

use crate::chart::draw_work_break_chart;
use crate::controller::Action;
use crate::model::{
    format_break_title, format_clock, format_hms, format_minutes_label, BreakKind, SessionPhase,
    SessionRecord, SessionStats, ThemePreset,
};
use crate::theme::{body_font, display_font, heading, lerp_color, mono_font, with_alpha, Palette};
use crate::view::{ease, resize_fade, title_safe_area, Mode, View, RESIZE_FADE};
use crate::APP_NAME;
use egui::{
    vec2, Align, Align2, Color32, Context, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2,
    ViewportCommand,
};
use std::time::Duration;

const FULL_DIGITS: f32 = 48.;
const HUD_DIGITS: f32 = 23.;
const SIDE_MARGIN: f32 = 16.;
const ANIMATION_INTERVAL: Duration = Duration::from_millis(32);

#[derive(Clone)]
struct Animation {
    last_phase: SessionPhase,
    last_pinned: bool,
    accent: Color32,
    bar_fill: f32,
    easing_fill: bool,
    bar_active: f32,
    eff_frac: f32,
    stop_vis: f32,
    phase_changed_at: f64,
    frame_time: f64,
    started_at: f64,
}

impl Animation {
    fn new(theme: &Palette, now: f64) -> Self {
        Self {
            accent: theme.primary,
            last_phase: SessionPhase::Idle,
            last_pinned: false,
            bar_fill: 0.20,
            easing_fill: false,
            bar_active: 0.0,
            eff_frac: 1.0,
            stop_vis: 1.0,
            phase_changed_at: now - 2.,
            frame_time: now,
            started_at: now,
        }
    }
}

pub fn appearance(ui: &mut Ui, selected: &mut ThemePreset, t: &Palette) {
    heading(ui, "COLOR THEME", t);
    ui.add_space(4.);
    let cols = if ui.available_width() < 478. { 2 } else { 3 };
    let w = ((ui.available_width() + 8.) / cols as f32 - 8.).floor();
    for row in ThemePreset::ALL.chunks(cols) {
        ui.horizontal(|ui| {
            for &preset in row {
                if cyber_theme_swatch(ui, t, preset, *selected == preset, vec2(w, 46.)).clicked() {
                    *selected = preset;
                }
            }
        });
        ui.add_space(4.);
    }
}

pub fn show(ctx: &Context, view: View<'_>) -> Option<Action> {
    let id = egui::Id::new("cyberpunk.animation");
    let now = ctx.input(|i| i.time);
    let anim = ctx
        .data(|d| d.get_temp::<Animation>(id))
        .unwrap_or_else(|| Animation::new(view.palette, now));
    let mut screen = Cyberpunk {
        view,
        theme: view.palette,
        stats: view
            .state
            .report()
            .map(|s| s.compute_stats(view.now_ms))
            .unwrap_or_default(),
        anim,
        action: None,
        clock_anchor: None,
    };
    if screen.step_animations(now) {
        ctx.request_repaint_after(ANIMATION_INTERVAL);
    }
    screen.draw(ctx);
    ctx.data_mut(|d| d.insert_temp(id, screen.anim));
    screen.action
}

struct Cyberpunk<'a> {
    view: View<'a>,
    theme: &'a Palette,
    anim: Animation,
    stats: SessionStats,
    action: Option<Action>,
    /// Position measured by the real layout when the moving clock owns the digits.
    clock_anchor: Option<(Pos2, Rect)>,
}

impl Cyberpunk<'_> {
    fn draw(&mut self, ctx: &Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(self.theme.bg))
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                let opened = self.view.mode.openness(screen.size());
                let fade = resize_fade(opened);
                let resizing = matches!(self.view.mode, Mode::Transition { .. });
                // Keep the clock in its slot while the controls start to fade.
                let center_weight = ease((opened.min(1. - opened) - 0.04) / 0.46);
                if fade > 0. {
                    let mut backdrop = ui.new_child(egui::UiBuilder::new().max_rect(screen));
                    backdrop.multiply_opacity(fade);
                    paint_hud_backdrop(&backdrop, self.theme, self.anim.accent);
                }

                // Measure the nearest layout in the live viewport. Use the
                // same widget IDs so it keeps the full window's scroll offset.
                if center_weight < 1. {
                    let mut builder = egui::UiBuilder::new().max_rect(screen);
                    if resizing {
                        builder = builder.disabled();
                    }
                    if fade == 1. {
                        builder = builder.invisible();
                    }
                    let mut layout = ui.new_child(builder);
                    layout.multiply_opacity(1. - fade);
                    if opened < 0.5 {
                        self.render_compact_hud(&mut layout);
                    } else if self.view.state.active_session.is_some() || fade < 1. {
                        self.render_full(&mut layout);
                    }
                }
                if resizing {
                    self.moving_clock(ui, opened, fade, center_weight);
                    self.action = None;
                }
            });
    }

    fn render_full(&mut self, ui: &mut Ui) {
        let now_ms = self.view.now_ms;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(self.theme.bg)
                    .inner_margin(egui::Margin {
                        left: SIDE_MARGIN,
                        right: SIDE_MARGIN,
                        top: 10.0,
                        bottom: 14.0,
                    }),
            )
            .show_inside(ui, |ui| {
                paint_hud_backdrop(ui, self.theme, self.anim.accent);
                self.render_header(ui);
                ui.add_space(12.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.view.state.active_session.is_some() {
                            self.render_active_screen(ui, now_ms);
                        } else {
                            self.render_home_screen(ui, now_ms);
                        }
                    });
            });
    }

    fn target_accent(&self, phase: SessionPhase) -> Color32 {
        match phase {
            SessionPhase::Idle | SessionPhase::Work | SessionPhase::BreakDone => self.theme.primary,
            SessionPhase::Waiting => self.theme.wait,
            SessionPhase::BreakReady | SessionPhase::Break => self.theme.secondary,
            SessionPhase::Interrupted => self.theme.danger,
        }
    }

    fn is_alert_pulsing(&self, phase: SessionPhase) -> bool {
        matches!(
            phase,
            SessionPhase::BreakReady | SessionPhase::BreakDone | SessionPhase::Interrupted
        )
    }

    fn pulse_wave(&self) -> f32 {
        let t = (self.anim.frame_time - self.anim.started_at) as f32;
        (t * 4.2).sin() * 0.5 + 0.5
    }

    fn transition_sweep_t(&self) -> f32 {
        let dt = (self.anim.frame_time - self.anim.phase_changed_at) as f32;
        let dur = 0.42;
        if dt >= dur {
            1.0
        } else {
            let x = dt / dur;
            1.0 - (1.0 - x).powi(3)
        }
    }

    fn phase_enter_t(&self) -> f32 {
        let dt = (self.anim.frame_time - self.anim.phase_changed_at) as f32;
        let dur = 0.26;
        if dt >= dur {
            1.0
        } else {
            let x = dt / dur;
            1.0 - (1.0 - x).powi(3)
        }
    }

    fn step_animations(&mut self, now: f64) -> bool {
        let now_ms = self.view.now_ms;
        let dt = ((now - self.anim.frame_time) as f32).clamp(0.001, 0.05);
        self.anim.frame_time = now;

        let phase = self.view.state.phase();
        let pinned = matches!(self.view.mode, Mode::Pinned);
        let phase_changed = phase != self.anim.last_phase;
        if matches!(self.view.mode, Mode::Transition { .. }) || self.anim.last_pinned != pinned {
            // A resize takes over from the phase sweep, even if a deadline
            // passes during the trip or the host switches layouts instantly.
            self.anim.phase_changed_at = now - 2.;
        } else if phase_changed {
            self.anim.phase_changed_at = now;
        }
        self.anim.last_phase = phase;
        self.anim.last_pinned = pinned;

        let target = self.target_accent(phase);
        let color_diff = (self.anim.accent.r() as i32 - target.r() as i32).abs()
            + (self.anim.accent.g() as i32 - target.g() as i32).abs()
            + (self.anim.accent.b() as i32 - target.b() as i32).abs();

        let color_animating = color_diff > 2;
        if color_animating {
            // Ensure integer colors converge even at high refresh rates.
            let factor = (1.0 - (-dt * 11.0).exp()).max(0.09);
            let next = lerp_color(self.anim.accent, target, factor);
            self.anim.accent = if self.anim.accent == next {
                target
            } else {
                next
            };
        } else {
            self.anim.accent = target;
        }

        // Smoothly interpolate progress bar fill, active glow, focus efficiency, and stop button visibility

        let (target_fill, target_active) = match self.view.state.progress(now_ms) {
            Some(fraction) => (fraction, 1.0),
            None if phase == SessionPhase::Work => (0.20, 0.0),
            None => (0.0, 0.0),
        };
        let target_eff = if phase == SessionPhase::Idle {
            1.0
        } else {
            (self.stats.work_pct / 100.0).clamp(0.0, 1.0) as f32
        };
        let target_stop = if matches!(phase, SessionPhase::BreakReady | SessionPhase::BreakDone) {
            0.0
        } else {
            1.0
        };

        let lerp_rate = 1.0 - (-dt * 12.0).exp();
        let snap_or_lerp = |cur: &mut f32, tgt: f32, eps: f32| -> bool {
            if (*cur - tgt).abs() <= eps {
                *cur = tgt;
                false
            } else {
                *cur += (tgt - *cur) * lerp_rate;
                true
            }
        };

        // Keep interpolating on every paint, but only schedule fast frames
        // for the initial jump. A moving target mustn't restart that loop.
        let fill_anim = snap_or_lerp(&mut self.anim.bar_fill, target_fill, 0.002);
        self.anim.easing_fill = fill_anim && (phase_changed || self.anim.easing_fill);
        let active_anim = snap_or_lerp(&mut self.anim.bar_active, target_active, 0.005);
        let eff_anim = snap_or_lerp(&mut self.anim.eff_frac, target_eff, 0.002);
        let stop_anim = snap_or_lerp(&mut self.anim.stop_vis, target_stop, 0.005);

        let sweep_active = self.transition_sweep_t() < 1.0;
        let enter_active = self.phase_enter_t() < 1.0;
        let pulse_active = self.is_alert_pulsing(phase);
        color_animating
            || self.anim.easing_fill
            || active_anim
            || (eff_anim && !pinned)
            || stop_anim
            || sweep_active
            || enter_active
            || pulse_active
    }

    fn schedule_progress(&self, ui: &Ui, bar: Rect) {
        let Some(pb) = self.view.state.countdown() else {
            return;
        };
        if ui.is_rect_visible(bar) {
            // The host already ticks every 200 ms. Ask for an earlier update
            // if the fill would travel more than a physical pixel.
            let pixels = (bar.width() * ui.ctx().pixels_per_point()).max(1.);
            let span_ms = (pb.phase_end_ms - pb.phase_start_ms).max(1);
            let per_pixel = Duration::from_millis((span_ms as f32 / pixels) as u64);
            ui.ctx()
                .request_repaint_after(per_pixel.max(ANIMATION_INTERVAL));
        }
    }

    fn badge(phase: SessionPhase) -> &'static str {
        match phase {
            SessionPhase::Idle => "STANDBY",
            SessionPhase::Work => "WORK",
            SessionPhase::Waiting => "WAIT",
            SessionPhase::BreakReady => "ACK BRK",
            SessionPhase::Break => "BREAK",
            SessionPhase::BreakDone => "ACK WRK",
            SessionPhase::Interrupted => "INT",
        }
    }

    fn clock(&mut self, painter: &egui::Painter, at: Pos2, size: f32) {
        if matches!(self.view.mode, Mode::Transition { .. }) {
            self.clock_anchor = Some((at, painter.clip_rect()));
        } else {
            painter.text(
                at,
                Align2::LEFT_CENTER,
                self.view.state.timer(self.view.now_ms),
                mono_font(size),
                self.anim.accent,
            );
        }
    }

    fn moving_clock(&self, ui: &Ui, opened: f32, fade: f32, center_weight: f32) {
        let screen = ui.max_rect();
        let size = egui::lerp(HUD_DIGITS..=FULL_DIGITS, ease(opened));
        let galley = ui.painter().layout_no_wrap(
            self.view.state.timer(self.view.now_ms),
            mono_font(size),
            self.anim.accent,
        );
        let half = galley.size() * 0.5;
        let middle = screen.center() - vec2(half.x, 0.);
        let mut p = ui.painter().clone();
        let at = if let Some((anchor, clip)) = self.clock_anchor {
            // Respect the scroll clip until the header has faded. Keep
            // moving digits below the macOS title bar even when scrolled.
            p.set_clip_rect(clip.lerp_towards(&screen, fade).intersect(screen));
            let pos = anchor.lerp(middle, center_weight);
            let mut safe = screen;
            safe.min.y += title_safe_area(ui.ctx()).y.min(screen.height());
            let inside = safe.shrink2(half.min(safe.size() * 0.5));
            let visible = inside.clamp(pos + vec2(half.x, 0.)) - vec2(half.x, 0.);
            pos.lerp(visible, fade)
        } else {
            // The full home screen has no timer. Wait until its launch
            // controls are gone before revealing the standby readout.
            p.set_opacity(ease((1. - opened - RESIZE_FADE) / 0.12));
            middle
        };
        p.galley(at - vec2(0., half.y), galley, self.anim.accent);
    }

    fn render_compact_hud(&mut self, ui: &mut Ui) {
        let screen = ui.max_rect();
        let safe = title_safe_area(ui.ctx());
        let phase = self.view.state.phase();
        let accent = self.anim.accent;
        let pulse = if self.is_alert_pulsing(phase) {
            self.pulse_wave()
        } else {
            0.0
        };
        let border_col = lerp_color(accent, Color32::WHITE, pulse * 0.35);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(self.theme.bg)
                    .stroke(Stroke::new(1.5_f32, border_col))
                    .inner_margin(egui::Margin {
                        left: 12.0,
                        right: 12.0,
                        top: safe.y,
                        bottom: 10.0,
                    }),
            )
            .show_inside(ui, |ui| {
                // Drag strip across top title area
                let top_drag = Rect::from_min_size(
                    Pos2::new(safe.x, 0.0),
                    Vec2::new((screen.width() - safe.x).max(80.0), safe.y),
                );
                let drag_resp = ui.interact(
                    top_drag,
                    egui::Id::new("compact_drag"),
                    Sense::click_and_drag(),
                );
                if drag_resp.drag_started() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                }

                // Subtle top rail
                ui.painter().rect_filled(
                    Rect::from_min_max(screen.min, Pos2::new(screen.max.x, screen.min.y + 2.5)),
                    0.0,
                    accent,
                );
                ui.painter().text(
                    Pos2::new(screen.center().x + 18.0, safe.y * 0.5),
                    Align2::CENTER_CENTER,
                    format!("{APP_NAME}  PINNED HUD"),
                    mono_font(9.5),
                    self.theme.text_muted,
                );

                // Row 1: status pill + timer + EXPAND (all vertically centered on the same axis)
                let row_h = 34.0;
                let row_w = ui.available_width();
                let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::hover());

                let badge = Self::badge(phase);

                let cy = row_rect.center().y;
                let pill_w = (badge.len() as f32 * 7.2 + 18.0).max(58.0);
                let pill_h = 22.0;
                let pill_rect = Rect::from_center_size(
                    Pos2::new(row_rect.min.x + pill_w * 0.5, cy),
                    Vec2::new(pill_w, pill_h),
                );
                {
                    let p = ui.painter();
                    p.rect(
                        pill_rect,
                        0.0,
                        with_alpha(accent, 34),
                        Stroke::new(1.0_f32, accent),
                    );
                    p.text(
                        pill_rect.center(),
                        Align2::CENTER_CENTER,
                        badge,
                        mono_font(10.5),
                        accent,
                    );
                    self.clock(p, Pos2::new(pill_rect.max.x + 12.0, cy), HUD_DIGITS);
                }

                let btn_size = Vec2::new(78.0, 28.0);
                let btn_rect = Rect::from_center_size(
                    Pos2::new(row_rect.max.x - btn_size.x * 0.5, cy),
                    btn_size,
                );
                let mut btn_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(btn_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                if cyber_button(
                    &mut btn_ui,
                    "EXPAND",
                    None,
                    btn_size,
                    [
                        self.theme.surface_2,
                        self.theme.secondary,
                        self.theme.secondary,
                    ],
                    true,
                )
                .clicked()
                {
                    self.action = Some(Action::TogglePin);
                }

                ui.add_space(5.0);

                // Reserved progress strip slot so the bottom action row never jumps
                // between phases; smoothly morphs between hairline rail and active bar.
                let bar_w = ui.available_width();
                let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 5.0), Sense::hover());
                self.schedule_progress(ui, bar_rect);
                let bar_active = self.anim.bar_active.clamp(0.0, 1.0);
                let bar_fill = self.anim.bar_fill.clamp(0.0, 1.0);
                let bp = ui.painter();
                // Subtle hairline rail always visible at low opacity
                let y = bar_rect.center().y;
                bp.line_segment(
                    [Pos2::new(bar_rect.min.x, y), Pos2::new(bar_rect.max.x, y)],
                    Stroke::new(
                        1.0_f32,
                        with_alpha(self.theme.border, ((1.0 - bar_active * 0.7) * 150.0) as u8),
                    ),
                );
                if bar_active > 0.01 {
                    let bg_a = (bar_active * 255.0) as u8;
                    bp.rect_filled(bar_rect, 0.0, with_alpha(self.theme.surface_2, bg_a));
                    let fill_w = (bar_w * bar_fill).max(2.0);
                    bp.rect_filled(
                        Rect::from_min_max(
                            bar_rect.min,
                            Pos2::new(
                                (bar_rect.min.x + fill_w).min(bar_rect.max.x),
                                bar_rect.max.y,
                            ),
                        ),
                        0.0,
                        with_alpha(accent, bg_a),
                    );
                }
                ui.add_space(5.0);

                // Bottom action row

                let controls = self.view.state.controls();
                let gap = 6.0;
                let w = ((ui.available_width() + gap) / controls.len() as f32 - gap).floor();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let t = self.theme;
                    for &action in controls {
                        let label = self.view.control_label(action, true).to_uppercase();
                        let (bg, fg, edge) = match action {
                            Action::Start | Action::Return => {
                                (t.primary, t.primary_fg, t.secondary)
                            }
                            Action::Acknowledge if phase == SessionPhase::BreakDone => {
                                (t.primary, t.primary_fg, t.secondary)
                            }
                            Action::Acknowledge => (t.secondary, Color32::BLACK, t.primary),
                            Action::Interrupt => (t.surface_2, t.danger, t.danger),
                            Action::Stop => (t.danger, Color32::WHITE, t.success),
                            Action::CancelWait => (t.surface_2, t.wait, t.wait),
                            _ => (t.surface_2, t.secondary, t.secondary),
                        };
                        if cyber_button(ui, &label, None, Vec2::new(w, 32.0), [bg, fg, edge], true)
                            .clicked()
                        {
                            self.action = Some(action);
                        }
                    }
                });
            });
    }

    fn render_header(&mut self, ui: &mut Ui) {
        let phase = self.view.state.phase();
        let accent = self.anim.accent;
        let pulse = if self.is_alert_pulsing(phase) {
            self.pulse_wave()
        } else {
            0.0
        };
        let (status_txt, status_col) = match phase {
            SessionPhase::Idle => ("STANDBY", self.theme.text_muted),
            SessionPhase::Work => ("WORKING", self.theme.primary),
            SessionPhase::Waiting => ("BREAK QUEUED", self.theme.wait),
            SessionPhase::BreakReady => ("ACK BREAK", self.theme.secondary),
            SessionPhase::Break => ("ON BREAK", self.theme.secondary),
            SessionPhase::BreakDone => ("ACK WORK", self.theme.primary),
            SessionPhase::Interrupted => ("INTERRUPTED", self.theme.danger),
        };

        let header_h = 36.0;
        let header_w = ui.available_width();
        let (header_rect, drag_resp) =
            ui.allocate_exact_size(Vec2::new(header_w, header_h), Sense::click_and_drag());
        if drag_resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let mut header_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(header_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );

        // Safe margin on left for macOS native traffic light buttons
        header_ui.add_space((title_safe_area(ui.ctx()).x - header_rect.left()).max(68.0));

        if header_w > 540.0 {
            egui::Frame::none()
                .fill(self.theme.primary)
                .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                .show(&mut header_ui, |ui| {
                    ui.label(
                        RichText::new("SYS//01")
                            .font(mono_font(10.5))
                            .color(self.theme.primary_fg)
                            .strong(),
                    );
                });
            header_ui.add_space(8.0);
        }
        let size = if header_w < 440.0 { 14.0 } else { 21.0 };
        let (name, suffix) = APP_NAME.split_at(APP_NAME.find('-').unwrap_or(APP_NAME.len()));
        let mut title = egui::text::LayoutJob::simple_singleline(
            name.into(),
            display_font(size),
            self.theme.text,
        );
        title.append(
            suffix,
            0.0,
            egui::TextFormat::simple(display_font(size), self.theme.primary),
        );
        header_ui.label(title);
        if header_w >= 770.0 {
            header_ui.add_space(10.0);
            header_ui.label(
                RichText::new("FOCUS TERMINAL")
                    .font(mono_font(10.0))
                    .color(with_alpha(self.theme.text_muted, 175)),
            );
        }

        header_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if cyber_button(
                ui,
                "CONFIG",
                None,
                Vec2::new(if header_w < 440.0 { 70.0 } else { 88.0 }, 30.0),
                [self.theme.surface_2, self.theme.text, self.theme.primary],
                true,
            )
            .clicked()
            {
                self.action = Some(Action::Settings);
            }

            ui.add_space(6.0);

            if cyber_button(
                ui,
                "PIN HUD",
                None,
                Vec2::new(if header_w < 440.0 { 70.0 } else { 92.0 }, 30.0),
                [
                    self.theme.surface_2,
                    self.theme.secondary,
                    self.theme.secondary,
                ],
                true,
            )
            .on_hover_text("Pin compact HUD above all windows (Cmd+Shift+P)")
            .clicked()
            {
                self.action = Some(Action::TogglePin);
            }

            ui.add_space(10.0);

            if header_w < 640.0 {
                return;
            }
            // Live status pill with indicator dot
            let pill_fill = with_alpha(
                status_col,
                if phase == SessionPhase::Idle { 18 } else { 32 },
            );
            let pill_border = lerp_color(status_col, Color32::WHITE, pulse * 0.45);
            egui::Frame::none()
                .fill(pill_fill)
                .stroke(Stroke::new(1.0_f32, pill_border))
                .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        let dot_alpha = if phase == SessionPhase::Idle {
                            160
                        } else {
                            (185.0 + pulse * 70.0) as u8
                        };
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            3.2,
                            with_alpha(status_col, dot_alpha),
                        );
                        ui.label(
                            RichText::new(status_txt)
                                .font(mono_font(10.5))
                                .color(status_col)
                                .strong(),
                        );
                    });
                });
        });

        ui.add_space(8.0);

        // Tactical divider rail
        let sep_w = ui.available_width();
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(sep_w, 2.5), Sense::hover());
        ui.painter()
            .rect_filled(sep_rect, 0.0, with_alpha(accent, 210));
        ui.painter().rect_filled(
            Rect::from_min_max(
                sep_rect.min,
                Pos2::new(sep_rect.min.x + 110.0, sep_rect.max.y),
            ),
            0.0,
            self.theme.secondary,
        );
    }

    fn render_stats_panel_sized(
        &mut self,
        ui: &mut Ui,
        size: Vec2,
        code: &str,
        title: &str,
        session: &SessionRecord,
        now_ms: i64,
    ) {
        let stats = self.stats;
        let copied_flash = self.view.copied;
        let narrow = size.x < 420.0;
        let accent = self.anim.accent;
        let sweep = self.transition_sweep_t();

        cyber_panel_sized(ui, self.theme, size, accent, sweep, |ui| {
            // Header row
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new(code)
                            .font(mono_font(10.0))
                            .color(self.theme.secondary),
                    );
                    ui.label(
                        RichText::new(title)
                            .font(display_font(if narrow { 17.0 } else { 21.0 }))
                            .color(self.theme.text),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (btn_lbl, bg, fg) = if copied_flash {
                        ("COPIED", self.theme.success, Color32::BLACK)
                    } else {
                        ("COPY STATS", self.theme.surface_2, self.theme.secondary)
                    };
                    if cyber_button(
                        ui,
                        btn_lbl,
                        None,
                        Vec2::new(108.0, 32.0),
                        [bg, fg, self.theme.secondary],
                        true,
                    )
                    .clicked()
                    {
                        self.action = Some(Action::CopyReport);
                    }
                });
            });

            ui.add_space(12.0);

            // Exact 3x2 KPI Card Matrix (guaranteed vertical card layout & zero clipping)
            let gap = 8.0;
            let avail_w = ui.available_width();
            let card_w = ((avail_w - gap * 2.0) / 3.0).floor().max(80.0);
            let card_h = 62.0;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                cyber_kpi_card(
                    ui,
                    self.theme,
                    Vec2::new(card_w, card_h),
                    "TOTAL",
                    &format_hms(stats.total_ms),
                    "session",
                    [self.theme.text, self.theme.border_bright],
                );
                cyber_kpi_card(
                    ui,
                    self.theme,
                    Vec2::new(card_w, card_h),
                    "WORK TIME",
                    &format_hms(stats.work_ms),
                    &format!("{:.1}%", stats.work_pct),
                    [self.theme.primary, self.theme.primary],
                );
                cyber_kpi_card(
                    ui,
                    self.theme,
                    Vec2::new(card_w, card_h),
                    "BREAK TIME",
                    &format_hms(stats.break_ms),
                    &format!("{:.1}%", stats.break_pct),
                    [self.theme.secondary, self.theme.secondary],
                );
            });

            ui.add_space(gap);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                cyber_kpi_card(
                    ui,
                    self.theme,
                    Vec2::new(card_w, card_h),
                    "INTERRUPTED",
                    &format_hms(stats.interrupt_ms),
                    &format!("{:.1}%", stats.interrupt_pct),
                    [self.theme.danger, self.theme.danger],
                );
                cyber_kpi_card(
                    ui,
                    self.theme,
                    Vec2::new(card_w, card_h),
                    "WORK : BREAK",
                    &stats.ratio_label(),
                    "ratio",
                    [self.theme.text, self.theme.border_bright],
                );
                let evt_val = format!("{}B / {}I", stats.breaks_taken, stats.interrupts_taken);
                cyber_kpi_card(
                    ui,
                    self.theme,
                    Vec2::new(card_w, card_h),
                    "EVENTS",
                    &evt_val,
                    "breaks / ints",
                    [self.theme.text, self.theme.border_bright],
                );
            });

            ui.add_space(14.0);

            // Chart header + legend
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if narrow {
                        "TIMELINE"
                    } else {
                        "SESSION ACCUMULATION"
                    })
                    .font(mono_font(10.0))
                    .color(self.theme.text_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(
                        RichText::new("■ B-INT")
                            .font(mono_font(10.0))
                            .color(self.theme.wait),
                    );
                    ui.label(
                        RichText::new("■ W-INT")
                            .font(mono_font(10.0))
                            .color(self.theme.danger),
                    );
                    ui.label(
                        RichText::new("■ BREAK")
                            .font(mono_font(10.0))
                            .color(self.theme.secondary),
                    );
                    ui.label(
                        RichText::new("■ WORK")
                            .font(mono_font(10.0))
                            .color(self.theme.primary),
                    );
                });
            });

            ui.add_space(6.0);

            // Fill remaining vertical space cleanly (reserve 18px for timeline bar + spacing)
            let chart_h = (ui.available_height() - 18.0).clamp(120.0, 320.0);
            draw_work_break_chart(ui, self.theme, session, now_ms, chart_h);
        });
    }

    fn render_home_screen(&mut self, ui: &mut Ui, now_ms: i64) {
        let avail = ui.available_size();
        let sweep = self.transition_sweep_t();

        if let Some(last) = self.view.state.last_session.as_ref() {
            // Allow the launch controls to occupy the full row on smaller screens.
            let top_h = 112.0;
            let gap = 14.0;
            let bottom_h = (avail.y - top_h - gap).max(432.0);

            cyber_panel_sized(
                ui,
                self.theme,
                Vec2::new(avail.x, top_h),
                self.theme.primary,
                sweep,
                |ui| {
                    ui.horizontal_centered(|ui| {
                        let t = self.theme;
                        let button_width = ((ui.available_width() - 28.) * 0.5).min(196.);
                        if avail.x >= 868. {
                            ui.vertical(|ui| {
                                ui.add_space(4.);
                                ui.label(RichText::new("FOCUS PROTOCOL // STANDBY")
                                    .font(mono_font(10.5)).color(t.secondary));
                                ui.label(RichText::new("READY TO INITIALIZE WORK SESSION")
                                    .font(display_font(24.)).color(t.primary));
                                ui.label(RichText::new("All break and interrupt controls stay locked until a session starts.")
                                    .font(body_font(12.5)).color(t.text_muted));
                            });
                        }
                        let button_size = Vec2::new(button_width, 52.);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cyber_button(
                                ui, "START SESSION", Some("INIT-01"), button_size,
                                [t.primary, t.primary_fg, t.secondary], true,
                            ).clicked() {
                                self.action = Some(Action::Start);
                            }
                            ui.add_space(10.);
                            if cyber_button(
                                ui, "RESUME SESSION", Some("CONT-02"), button_size,
                                [t.surface_2, t.secondary, t.secondary], true,
                            ).on_hover_text("Continue from the last stored session").clicked() {
                                self.action = Some(Action::Resume);
                            }
                        });
                    });
                },
            );

            ui.add_space(gap);

            self.render_stats_panel_sized(
                ui,
                Vec2::new(avail.x, bottom_h),
                "LOG//LAST",
                "LAST SESSION REPORT_",
                last,
                now_ms,
            );
        } else {
            // Centered hero launch card when no prior session exists
            let card_w = 580.0_f32.min(avail.x);
            let card_h = 264.0;
            let top_pad = ((avail.y - card_h) * 0.42).max(20.0);
            let left_pad = ((avail.x - card_w) * 0.5).max(0.0);

            ui.add_space(top_pad);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                cyber_panel_sized(
                    ui,
                    self.theme,
                    Vec2::new(card_w, card_h),
                    self.theme.primary,
                    sweep,
                    |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(18.0);
                            ui.label(
                                RichText::new("FOCUS PROTOCOL // LOCKED")
                                    .font(mono_font(11.0))
                                    .color(self.theme.secondary),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("BEGIN WORK SESSION")
                                    .font(display_font(if card_w < 410. { 27. } else { 34. }))
                                    .color(self.theme.primary),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(
                                    "All controls stay locked until you initialize a session.",
                                )
                                .font(body_font(13.5))
                                .color(self.theme.text_muted),
                            );
                            ui.add_space(26.0);
                            if cyber_button(
                                ui,
                                "START SESSION",
                                Some("INIT-01"),
                                Vec2::new(260.0, 54.0),
                                [
                                    self.theme.primary,
                                    self.theme.primary_fg,
                                    self.theme.secondary,
                                ],
                                true,
                            )
                            .clicked()
                            {
                                self.action = Some(Action::Start);
                            }
                        });
                    },
                );
            });
        }
    }

    fn render_active_screen(&mut self, ui: &mut Ui, now_ms: i64) {
        let Some(active_snapshot) = self.view.state.active_session.as_ref() else {
            return;
        };

        let avail = ui.available_size();
        let col_gap = 14.0;
        // Avoid switching columns while the control deck fades past its breakpoint.
        let stacked = match self.view.mode {
            Mode::Transition { expanded_size, .. } => expanded_size.x - 2. * SIDE_MARGIN < 816.,
            _ => avail.x < 816.,
        };
        let (left_w, right_w, deck_h, layout) = if stacked {
            (avail.x, avail.x, 540., Layout::top_down(Align::LEFT))
        } else {
            let left = ((avail.x - col_gap) * 0.465).floor().max(380.);
            (
                left,
                avail.x - col_gap - left,
                avail.y.max(540.),
                Layout::left_to_right(Align::TOP),
            )
        };

        let phase = active_snapshot.phase;
        let accent = self.anim.accent;
        let sweep = self.transition_sweep_t();
        let enter_t = self.phase_enter_t();
        let pulse = if self.is_alert_pulsing(phase) {
            self.pulse_wave()
        } else {
            0.0
        };

        ui.with_layout(layout, |ui| {
            ui.spacing_mut().item_spacing.x = col_gap;

            // Left Column: Control Deck
            cyber_panel_sized(
                ui,
                self.theme,
                Vec2::new(left_w, deck_h),
                accent,
                sweep,
                |ui| {
                    // Header row (fixed 42px height so hiding STOP SESSION during ACK never shifts layout)
                    let hdr_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        Vec2::new(hdr_w, 42.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new("RUN//LIVE")
                                        .font(mono_font(10.0))
                                        .color(self.theme.secondary),
                                );
                                let heading = match phase {
                                    SessionPhase::Waiting => "BREAK QUEUED_",
                                    SessionPhase::BreakReady => "BREAK READY_",
                                    SessionPhase::Break => "ON BREAK_",
                                    SessionPhase::BreakDone => "BREAK COMPLETE_",
                                    SessionPhase::Interrupted => "INTERRUPTED_",
                                    _ => "WORKING_",
                                };
                                let heading_col = with_alpha(
                                    self.theme.text,
                                    ((0.35 + 0.65 * enter_t) * 255.0) as u8,
                                );
                                ui.label(
                                    RichText::new(heading)
                                        .font(display_font(22.0))
                                        .color(heading_col),
                                );
                            });

                            let stop_vis = self.anim.stop_vis.clamp(0.0, 1.0);
                            let stop_interactive =
                                self.view.state.controls().contains(&Action::Stop);
                            if stop_vis > 0.02 {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.multiply_opacity(stop_vis);
                                    let resp = cyber_button(
                                        ui,
                                        "STOP SESSION",
                                        Some("END-00"),
                                        Vec2::new(140.0, 40.0),
                                        [self.theme.danger, Color32::WHITE, self.theme.success],
                                        stop_interactive,
                                    );
                                    if stop_interactive && resp.clicked() {
                                        self.action = Some(Action::Stop);
                                    }
                                });
                            }
                        },
                    );

                    ui.add_space(12.0);

                    // Hero Timer Box
                    let box_w = ui.available_width();
                    let timer_border = if self.is_alert_pulsing(phase) {
                        lerp_color(accent, Color32::WHITE, pulse * 0.45)
                    } else {
                        self.theme.border_bright
                    };

                    let timer_box = egui::Frame::none()
                        .fill(self.theme.surface_deep)
                        .stroke(Stroke::new(
                            if self.is_alert_pulsing(phase) {
                                1.5
                            } else {
                                1.0_f32
                            },
                            timer_border,
                        ))
                        .inner_margin(egui::Margin::same(16.0))
                        .show(ui, |ui| {
                            ui.set_width((box_w - 32.0).max(200.0));

                            // Metadata row (concise labels so they NEVER collide)
                            ui.horizontal(|ui| {
                                let lbl = match phase {
                                    SessionPhase::Waiting => "WAIT COUNTDOWN",
                                    SessionPhase::BreakReady => "ALERT LOOPING",
                                    SessionPhase::Break => "BREAK REMAINING",
                                    SessionPhase::BreakDone => "ALERT LOOPING",
                                    SessionPhase::Interrupted => "INTERRUPT ELAPSED",
                                    _ => "SESSION ELAPSED",
                                };
                                let lbl_col = if self.is_alert_pulsing(phase) {
                                    accent
                                } else {
                                    self.theme.text_muted
                                };
                                ui.label(
                                    RichText::new(lbl)
                                        .font(mono_font(10.5))
                                        .color(with_alpha(
                                            lbl_col,
                                            ((0.4 + 0.6 * enter_t) * 255.0) as u8,
                                        ))
                                        .strong(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "STARTED {}",
                                            format_clock(active_snapshot.record.started_at_ms)
                                        ))
                                        .font(mono_font(10.5))
                                        .color(self.theme.text_muted),
                                    );
                                });
                            });

                            ui.add_space(10.0);

                            let (t_rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 58.0),
                                Sense::hover(),
                            );
                            self.clock(ui.painter(), t_rect.left_center(), FULL_DIGITS);

                            // Reserved contextual phase slot (exact 58px height, zero item_spacing.y)
                            // so every single state produces the exact same Hero Timer Box height.
                            ui.add_space(10.0);
                            let slot_w = ui.available_width();
                            ui.allocate_ui_with_layout(
                                Vec2::new(slot_w, 58.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.multiply_opacity(0.35 + 0.65 * enter_t);

                                    if phase == SessionPhase::BreakReady {
                                        ui.add_space(7.0);
                                        let dur_lbl = active_snapshot
                                            .pending_break
                                            .as_ref()
                                            .map(|pb| {
                                                format_minutes_label(
                                                    (pb.break_ms as f64) / 60_000.0,
                                                )
                                                .to_uppercase()
                                            })
                                            .unwrap_or_default();
                                        let btn_bg = lerp_color(
                                            self.theme.secondary,
                                            Color32::WHITE,
                                            pulse * 0.2,
                                        );
                                        if cyber_button(
                                            ui,
                                            &format!("ACKNOWLEDGE & START {dur_lbl} BREAK"),
                                            Some("ACK-01"),
                                            Vec2::new(ui.available_width(), 44.0),
                                            [btn_bg, Color32::BLACK, self.theme.primary],
                                            true,
                                        )
                                        .clicked()
                                        {
                                            self.action = Some(Action::Acknowledge);
                                        }
                                    } else if phase == SessionPhase::BreakDone {
                                        ui.add_space(7.0);
                                        let btn_bg = lerp_color(
                                            self.theme.primary,
                                            Color32::WHITE,
                                            pulse * 0.2,
                                        );
                                        if cyber_button(
                                            ui,
                                            "ACKNOWLEDGE & RESUME WORK",
                                            Some("ACK-02"),
                                            Vec2::new(ui.available_width(), 44.0),
                                            [btn_bg, self.theme.primary_fg, self.theme.secondary],
                                            true,
                                        )
                                        .clicked()
                                        {
                                            self.action = Some(Action::Acknowledge);
                                        }
                                    } else if phase == SessionPhase::Interrupted {
                                        ui.add_space(7.0);
                                        if cyber_button(
                                            ui,
                                            active_snapshot.resume_from_interrupt_label(),
                                            Some("RES-01"),
                                            Vec2::new(ui.available_width(), 44.0),
                                            [
                                                self.theme.primary,
                                                self.theme.primary_fg,
                                                self.theme.secondary,
                                            ],
                                            true,
                                        )
                                        .clicked()
                                        {
                                            self.action = Some(Action::Return);
                                        }
                                    } else {
                                        // Smoothly animated progress bar shared by Work, Waiting, and Break
                                        let bar_w = ui.available_width();
                                        let (bar_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(bar_w, 10.0),
                                            Sense::hover(),
                                        );
                                        self.schedule_progress(ui, bar_rect);
                                        let fill_frac = self.anim.bar_fill.clamp(0.0, 1.0);
                                        let active_blend = self.anim.bar_active.clamp(0.0, 1.0);
                                        let bp = ui.painter();
                                        bp.rect(
                                            bar_rect,
                                            0.0,
                                            self.theme.surface_2,
                                            Stroke::new(1.0_f32, self.theme.border),
                                        );
                                        let fill_w = (bar_w * fill_frac).max(2.0);
                                        let fill_col = with_alpha(
                                            accent,
                                            ((0.68 + 0.32 * active_blend) * 255.0) as u8,
                                        );
                                        let fill_max_x =
                                            (bar_rect.min.x + fill_w).min(bar_rect.max.x - 1.0);
                                        bp.rect_filled(
                                            Rect::from_min_max(
                                                Pos2::new(
                                                    bar_rect.min.x + 1.0,
                                                    bar_rect.min.y + 1.0,
                                                ),
                                                Pos2::new(fill_max_x, bar_rect.max.y - 1.0),
                                            ),
                                            0.0,
                                            fill_col,
                                        );
                                        if active_blend > 0.05 {
                                            bp.rect_filled(
                                                Rect::from_min_max(
                                                    Pos2::new(
                                                        (fill_max_x - 3.0)
                                                            .max(bar_rect.min.x + 1.0),
                                                        bar_rect.min.y + 1.0,
                                                    ),
                                                    Pos2::new(fill_max_x, bar_rect.max.y - 1.0),
                                                ),
                                                0.0,
                                                with_alpha(
                                                    Color32::WHITE,
                                                    (active_blend * 180.0) as u8,
                                                ),
                                            );
                                        }

                                        ui.add_space(12.0);

                                        if let Some(frac) = self.view.state.progress(now_ms) {
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(bar_w, 30.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{}%{}",
                                                            (frac * 100.0).round() as u32,
                                                            if bar_w < 350. {
                                                                ""
                                                            } else {
                                                                " COMPLETE"
                                                            }
                                                        ))
                                                        .font(mono_font(10.0))
                                                        .color(self.theme.text_muted),
                                                    );
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            if phase == SessionPhase::Waiting {
                                                                if cyber_button(
                                                                    ui,
                                                                    "SKIP WAIT",
                                                                    None,
                                                                    Vec2::new(104.0, 30.0),
                                                                    [
                                                                        self.theme.surface_2,
                                                                        self.theme.secondary,
                                                                        self.theme.secondary,
                                                                    ],
                                                                    true,
                                                                )
                                                                .clicked()
                                                                {
                                                                    self.action =
                                                                        Some(Action::SkipWait);
                                                                }
                                                                ui.add_space(6.0);
                                                                if cyber_button(
                                                                    ui,
                                                                    "CANCEL WAIT",
                                                                    None,
                                                                    Vec2::new(118.0, 30.0),
                                                                    [
                                                                        self.theme.surface_2,
                                                                        self.theme.wait,
                                                                        self.theme.wait,
                                                                    ],
                                                                    true,
                                                                )
                                                                .clicked()
                                                                {
                                                                    self.action =
                                                                        Some(Action::CancelWait);
                                                                }
                                                            } else if phase == SessionPhase::Break
                                                                && cyber_button(
                                                                    ui,
                                                                    "END BREAK EARLY",
                                                                    None,
                                                                    Vec2::new(148.0, 30.0),
                                                                    [
                                                                        self.theme.surface_2,
                                                                        self.theme.secondary,
                                                                        self.theme.secondary,
                                                                    ],
                                                                    true,
                                                                )
                                                                .clicked()
                                                            {
                                                                self.action =
                                                                    Some(Action::EndBreak);
                                                            }
                                                        },
                                                    );
                                                },
                                            );
                                        } else {
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(bar_w, 30.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                    RichText::new(
                                                        "FOCUS STREAM ACTIVE // NO BREAK QUEUED",
                                                    )
                                                    .font(mono_font(10.0))
                                                    .color(self.theme.text_muted),
                                                );
                                                },
                                            );
                                        }
                                    }
                                },
                            );
                        });

                    // Left neon accent rail + state-change scanline wipe across Hero Timer Box
                    let tr = timer_box.response.rect;
                    ui.painter().rect_filled(
                        Rect::from_min_max(tr.min, Pos2::new(tr.min.x + 4.0, tr.max.y)),
                        0.0,
                        accent,
                    );
                    if sweep < 0.995 {
                        let fade = (1.0 - sweep).clamp(0.0, 1.0);
                        let scan_x = tr.min.x + 4.0 + (tr.width() - 6.0) * sweep;
                        let trail_w = 56.0 * fade;
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                Pos2::new((scan_x - trail_w).max(tr.min.x + 4.0), tr.min.y + 1.0),
                                Pos2::new(scan_x, tr.max.y - 1.0),
                            ),
                            0.0,
                            with_alpha(accent, (fade * 34.0) as u8),
                        );
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                Pos2::new((scan_x - 2.0).max(tr.min.x + 4.0), tr.min.y + 1.0),
                                Pos2::new(scan_x, tr.max.y - 1.0),
                            ),
                            0.0,
                            with_alpha(accent, (fade * 170.0) as u8),
                        );
                    }

                    ui.add_space(12.0);

                    // Live Focus Efficiency & Protocol Readout Strip
                    let eff_frac = self.anim.eff_frac.clamp(0.0, 1.0);
                    let proto_w = ui.available_width();
                    let (proto_rect, _) =
                        ui.allocate_exact_size(Vec2::new(proto_w, 54.0), Sense::hover());
                    {
                        let p = ui.painter();
                        p.rect(
                            proto_rect,
                            0.0,
                            self.theme.surface_deep,
                            Stroke::new(1.0_f32, self.theme.border),
                        );
                        p.text(
                            Pos2::new(proto_rect.min.x + 12.0, proto_rect.min.y + 10.0),
                            Align2::LEFT_TOP,
                            "FOCUS EFFICIENCY",
                            mono_font(9.5),
                            self.theme.text_muted,
                        );
                        p.text(
                            Pos2::new(proto_rect.max.x - 12.0, proto_rect.min.y + 10.0),
                            Align2::RIGHT_TOP,
                            format!(
                                "{:.1}% WORK  |  {} SEGMENTS",
                                self.stats.work_pct,
                                active_snapshot.record.segments().len()
                            ),
                            mono_font(9.5),
                            self.theme.primary,
                        );

                        // Segmented efficiency bar
                        let bar_r = Rect::from_min_max(
                            Pos2::new(proto_rect.min.x + 12.0, proto_rect.max.y - 18.0),
                            Pos2::new(proto_rect.max.x - 12.0, proto_rect.max.y - 10.0),
                        );
                        p.rect_filled(bar_r, 0.0, self.theme.surface_2);
                        let filled_w = (bar_r.width() * eff_frac).max(2.0);
                        p.rect_filled(
                            Rect::from_min_max(
                                bar_r.min,
                                Pos2::new((bar_r.min.x + filled_w).min(bar_r.max.x), bar_r.max.y),
                            ),
                            0.0,
                            accent,
                        );
                        // Subtle tactical tick marks across bar
                        for i in 1..10 {
                            let tx = bar_r.min.x + bar_r.width() * (i as f32 / 10.0);
                            p.line_segment(
                                [Pos2::new(tx, bar_r.min.y), Pos2::new(tx, bar_r.max.y)],
                                Stroke::new(1.0_f32, self.theme.bg),
                            );
                        }
                    }

                    // Push bottom controls smoothly toward the bottom of the Control Deck
                    // (constant 162px height across all states so REQUEST BREAK never shifts)
                    let bottom_block_h = 162.0;
                    let spacer = (ui.available_height() - bottom_block_h).max(12.0);
                    ui.add_space(spacer);

                    // Fixed 40px Interrupt slot (button normally; tactical status bar when Interrupted)
                    if self.view.state.controls().contains(&Action::Interrupt) {
                        if cyber_button(
                            ui,
                            "INTERRUPT NOW",
                            Some("INT-01"),
                            Vec2::new(ui.available_width(), 40.0),
                            [self.theme.surface_2, self.theme.danger, self.theme.danger],
                            true,
                        )
                        .clicked()
                        {
                            self.action = Some(Action::Interrupt);
                        }
                    } else {
                        let (int_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 40.0),
                            Sense::hover(),
                        );
                        let p = ui.painter();
                        let status_col =
                            lerp_color(self.theme.danger, Color32::WHITE, pulse * 0.25);
                        p.rect(
                            int_rect,
                            0.0,
                            with_alpha(self.theme.danger, 18),
                            Stroke::new(1.0_f32, with_alpha(status_col, 140)),
                        );
                        p.rect_filled(
                            Rect::from_min_max(
                                int_rect.min,
                                Pos2::new(int_rect.min.x + 3.0, int_rect.max.y),
                            ),
                            0.0,
                            status_col,
                        );
                        p.text(
                            int_rect.center(),
                            Align2::CENTER_CENTER,
                            if phase == SessionPhase::Interrupted {
                                "INTERRUPTION ACTIVE // RESUME ABOVE"
                            } else {
                                "ALERT ACTIVE // ACKNOWLEDGE ABOVE"
                            },
                            mono_font(10.5),
                            status_col,
                        );
                    }
                    ui.add_space(14.0);

                    // Request Break header
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("REQUEST BREAK")
                                .font(display_font(15.0))
                                .color(self.theme.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new("WAIT -> ALERT -> ACK")
                                    .font(mono_font(9.5))
                                    .color(self.theme.text_muted),
                            );
                        });
                    });

                    ui.add_space(8.0);

                    let can_request = self
                        .view
                        .state
                        .controls()
                        .contains(&Action::Request(BreakKind::Short));
                    let short_queued = active_snapshot
                        .pending_break
                        .as_ref()
                        .map(|p| p.kind == BreakKind::Short && phase == SessionPhase::Waiting)
                        .unwrap_or(false);
                    let long_queued = active_snapshot
                        .pending_break
                        .as_ref()
                        .map(|p| p.kind == BreakKind::Long && phase == SessionPhase::Waiting)
                        .unwrap_or(false);

                    let sw = format_minutes_label(self.view.config.short_wait_min);
                    let sb = format_minutes_label(self.view.config.short_break_min);
                    let lw = format_minutes_label(self.view.config.long_wait_min);
                    let lb = format_minutes_label(self.view.config.long_break_min);

                    let card_gap = 10.0;
                    let card_w = ((ui.available_width() - card_gap) * 0.5).floor().max(130.0);
                    let card_h = 72.0;

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = card_gap;
                        if cyber_break_card(
                            ui,
                            self.theme,
                            Vec2::new(card_w, card_h),
                            [
                                &format_break_title(self.view.config.short_break_min),
                                &format!("{sw} wait -> {sb} brk"),
                                "BRK-05",
                            ],
                            short_queued,
                            can_request,
                        )
                        .clicked()
                        {
                            self.action = Some(Action::Request(BreakKind::Short));
                        }
                        if cyber_break_card(
                            ui,
                            self.theme,
                            Vec2::new(card_w, card_h),
                            [
                                &format_break_title(self.view.config.long_break_min),
                                &format!("{lw} wait -> {lb} brk"),
                                "BRK-30",
                            ],
                            long_queued,
                            can_request,
                        )
                        .clicked()
                        {
                            self.action = Some(Action::Request(BreakKind::Long));
                        }
                    });
                },
            );

            if stacked {
                ui.add_space(col_gap);
            }
            // Live session telemetry and chart
            self.render_stats_panel_sized(
                ui,
                Vec2::new(right_w, deck_h),
                "TEL//02",
                "SESSION TELEMETRY_",
                &active_snapshot.record,
                now_ms,
            );
        });
    }
}

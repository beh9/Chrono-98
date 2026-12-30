use crate::model::{SegmentKind, SessionRecord};
use crate::theme::{mono_font, with_alpha, Palette};
use egui::{Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

fn format_axis_time(sec: f64) -> String {
    if sec < 60.0 {
        format!("{}s", sec.round() as u64)
    } else if sec < 3600.0 {
        let mins = sec / 60.0;
        if (mins - mins.round()).abs() < 0.05 {
            format!("{}m", mins.round() as u64)
        } else {
            format!("{mins:.1}m")
        }
    } else {
        format!("{:.1}h", sec / 3600.0)
    }
}

#[derive(Default)]
struct SeriesPoint {
    t: f64,
    work: f64,
    brk: f64,
    work_int: f64,
    break_int: f64,
}

fn build_series(session: &SessionRecord, end_ms: i64) -> Vec<SeriesPoint> {
    let mut points = Vec::with_capacity(session.segments().len() + 1);
    points.push(SeriesPoint::default());
    let mut cum_total = 0.0f64;
    let mut cum_work = 0.0f64;
    let mut cum_brk = 0.0f64;
    let mut cum_work_int = 0.0f64;
    let mut cum_break_int = 0.0f64;

    for seg in session.segments() {
        let seg_end = seg.end_ms.unwrap_or(end_ms);
        let dur_sec = ((seg_end - seg.start_ms).max(0) as f64) / 1000.0;
        cum_total += dur_sec;
        match seg.kind {
            SegmentKind::Break => cum_brk += dur_sec,
            SegmentKind::Interrupt => cum_work_int += dur_sec,
            SegmentKind::BreakInterrupt => cum_break_int += dur_sec,
            SegmentKind::Work | SegmentKind::Wait => cum_work += dur_sec,
        }
        points.push(SeriesPoint {
            t: cum_total,
            work: cum_work,
            brk: cum_brk,
            work_int: cum_work_int,
            break_int: cum_break_int,
        });
    }
    points
}

fn sample_series(points: &[SeriesPoint], target_t: f64) -> (f64, f64, f64, f64) {
    if points.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let i = points.partition_point(|p| p.t < target_t);
    if i == 0 {
        return (
            points[0].work,
            points[0].brk,
            points[0].work_int,
            points[0].break_int,
        );
    }
    if let Some(b) = points.get(i) {
        let a = &points[i - 1];
        let span = (b.t - a.t).max(1e-6);
        let f = ((target_t - a.t) / span).clamp(0.0, 1.0);
        return (
            a.work + (b.work - a.work) * f,
            a.brk + (b.brk - a.brk) * f,
            a.work_int + (b.work_int - a.work_int) * f,
            a.break_int + (b.break_int - a.break_int) * f,
        );
    }
    let last = points.last().unwrap();
    (last.work, last.brk, last.work_int, last.break_int)
}

fn tessellator(ui: &Ui) -> egui::epaint::Tessellator {
    let mut tessellator = egui::epaint::Tessellator::new(
        ui.ctx().pixels_per_point(),
        ui.ctx().tessellation_options(|o| *o),
        [0, 0],
        vec![],
    );
    tessellator.set_clip_rect(ui.clip_rect());
    tessellator
}

fn fill_series(ui: &Ui, points: &[Pos2], baseline: f32, color: Color32) {
    let painter = ui.painter();
    let quads = points.windows(2).map(|win| {
        [
            win[0],
            win[1],
            Pos2::new(win[1].x, baseline),
            Pos2::new(win[0].x, baseline),
        ]
    });
    // Leave opacity and disabled-state tinting to egui during a resize.
    if !ui.is_enabled() || painter.opacity() < 1. || points.len() == 2 {
        painter.extend(quads.map(|quad| Shape::convex_polygon(quad.to_vec(), color, Stroke::NONE)));
        return;
    }

    // Preserve the antialiased edges between every pair of samples while
    // reusing one path buffer instead of allocating a shape per segment.
    let mut tessellator = tessellator(ui);
    let mut mesh = egui::Mesh::default();
    mesh.reserve_vertices(8 * (points.len() - 1));
    mesh.reserve_triangles(10 * (points.len() - 1));
    let mut path =
        egui::epaint::PathShape::convex_polygon(Vec::with_capacity(4), color, Stroke::NONE);
    for quad in quads {
        path.points.clear();
        path.points.extend(quad);
        tessellator.tessellate_path(&path, &mut mesh);
    }
    painter.add(mesh);
}

pub fn draw_work_break_chart(
    ui: &mut Ui,
    t: &Palette,
    session: &SessionRecord,
    now_ms: i64,
    chart_height: f32,
) {
    let end_ms = session.ended_at_ms.unwrap_or(now_ms);
    let avail_w = ui.available_width().max(180.0);
    let desired = Vec2::new(avail_w, chart_height.max(110.0));
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let points = build_series(session, end_ms);
        let painter = ui.painter();
        painter.rect(rect, 0.0, t.surface_deep, Stroke::new(1.0_f32, t.border));

        let pad_l = 42.0;
        let pad_r = 14.0;
        let pad_t = 14.0;
        let pad_b = 24.0;
        let plot = Rect::from_min_max(
            Pos2::new(rect.min.x + pad_l, rect.min.y + pad_t),
            Pos2::new(rect.max.x - pad_r, rect.max.y - pad_b),
        );

        // All four series are cumulative and start at zero.
        let last = points.last().unwrap();
        let max_y = last
            .work
            .max(last.brk)
            .max(last.work_int)
            .max(last.break_int)
            .max(10.);
        let max_x = last.t.max(10.);

        let x_of = |sec: f64| plot.min.x + ((sec / max_x) as f32) * plot.width();
        let y_of = |val: f64| plot.max.y - ((val / max_y) as f32) * plot.height();

        // Horizontal grid & Y labels
        let grid_col = with_alpha(t.secondary, 22);
        let grid_v_col = with_alpha(t.border_bright, 36);
        for i in 0..=4 {
            let val = (max_y / 4.0) * (i as f64);
            let y = y_of(val);
            painter.line_segment(
                [Pos2::new(plot.min.x, y), Pos2::new(plot.max.x, y)],
                Stroke::new(1.0_f32, grid_col),
            );
            painter.text(
                Pos2::new(plot.min.x - 6.0, y),
                Align2::RIGHT_CENTER,
                format_axis_time(val),
                mono_font(9.5),
                t.text_muted,
            );
        }

        // Vertical grid & X labels
        for i in 0..=4 {
            let sec = (max_x / 4.0) * (i as f64);
            let x = x_of(sec);
            if i > 0 && i < 4 {
                painter.line_segment(
                    [Pos2::new(x, plot.min.y), Pos2::new(x, plot.max.y)],
                    Stroke::new(1.0_f32, grid_v_col),
                );
            }
            // At high zoom the end labels can run into the quarter marks.
            // Keep the grid and label just the start, midpoint and end.
            if plot.width() < 184. && i % 2 == 1 {
                continue;
            }
            let align = if i == 0 {
                Align2::LEFT_TOP
            } else if i == 4 {
                Align2::RIGHT_TOP
            } else {
                Align2::CENTER_TOP
            };
            painter.text(
                Pos2::new(x, plot.max.y + 6.0),
                align,
                format_axis_time(sec),
                mono_font(9.5),
                t.text_muted,
            );
        }

        // Plot axis baseline
        painter.line_segment(
            [
                Pos2::new(plot.min.x, plot.max.y),
                Pos2::new(plot.max.x, plot.max.y),
            ],
            Stroke::new(1.0_f32, t.border_bright),
        );

        let draw_series = |pick: fn(&SeriesPoint) -> f64, line_col: Color32, fill_alpha: u8| {
            if points.len() < 2 {
                return;
            }
            let line_pts: Vec<Pos2> = points
                .iter()
                .map(|p| Pos2::new(x_of(p.t), y_of(pick(p))))
                .collect();

            fill_series(
                ui,
                &line_pts,
                plot.bottom(),
                with_alpha(line_col, fill_alpha),
            );

            // Soft glow stroke + crisp core line
            painter.add(Shape::line(
                line_pts.clone(),
                Stroke::new(4.5_f32, with_alpha(line_col, 38)),
            ));
            let last = *line_pts.last().unwrap();
            painter.add(Shape::line(line_pts, Stroke::new(2.0_f32, line_col)));
            painter.circle_stroke(last, 5.5, Stroke::new(1.0_f32, with_alpha(line_col, 140)));
            painter.circle_filled(last, 3.0, line_col);
        };

        draw_series(|p| p.work, t.primary, 32);
        draw_series(|p| p.brk, t.secondary, 36);
        draw_series(|p| p.work_int, t.danger, 34);
        draw_series(|p| p.break_int, t.wait, 32);

        // Interactive hover crosshair & tactical readout
        if let Some(hover_pos) = resp.hover_pos() {
            if plot.contains(hover_pos) {
                let frac = ((hover_pos.x - plot.min.x) / plot.width()).clamp(0.0, 1.0) as f64;
                let hover_t = frac * max_x;
                let (w_s, b_s, wi_s, bi_s) = sample_series(&points, hover_t);

                painter.line_segment(
                    [
                        Pos2::new(hover_pos.x, plot.min.y),
                        Pos2::new(hover_pos.x, plot.max.y),
                    ],
                    Stroke::new(1.0_f32, with_alpha(t.secondary, 130)),
                );

                let tip_w = 156.0;
                let tip_h = 54.0;
                let tx = if hover_pos.x + tip_w + 10.0 < plot.max.x {
                    hover_pos.x + 8.0
                } else {
                    (hover_pos.x - tip_w - 8.0).max(plot.min.x + 4.0)
                };
                let ty = (plot.min.y + 6.0).min(plot.max.y - tip_h - 4.0);
                let tip_rect = Rect::from_min_size(Pos2::new(tx, ty), Vec2::new(tip_w, tip_h));

                painter.rect(
                    tip_rect,
                    0.0,
                    with_alpha(t.surface, 240),
                    Stroke::new(1.0_f32, t.secondary),
                );
                painter.text(
                    Pos2::new(tip_rect.min.x + 8.0, tip_rect.min.y + 7.0),
                    Align2::LEFT_TOP,
                    format!("T+{}", format_axis_time(hover_t)),
                    mono_font(9.5),
                    t.text_muted,
                );
                painter.text(
                    Pos2::new(tip_rect.min.x + 8.0, tip_rect.min.y + 21.0),
                    Align2::LEFT_TOP,
                    format!("WRK {}", format_axis_time(w_s)),
                    mono_font(10.0),
                    t.primary,
                );
                painter.text(
                    Pos2::new(tip_rect.min.x + 82.0, tip_rect.min.y + 21.0),
                    Align2::LEFT_TOP,
                    format!("BRK {}", format_axis_time(b_s)),
                    mono_font(10.0),
                    t.secondary,
                );
                painter.text(
                    Pos2::new(tip_rect.min.x + 8.0, tip_rect.min.y + 36.0),
                    Align2::LEFT_TOP,
                    format!("W-I {}", format_axis_time(wi_s)),
                    mono_font(10.0),
                    t.danger,
                );
                painter.text(
                    Pos2::new(tip_rect.min.x + 82.0, tip_rect.min.y + 36.0),
                    Align2::LEFT_TOP,
                    format!("B-I {}", format_axis_time(bi_s)),
                    mono_font(10.0),
                    t.wait,
                );
            }
        }
    }

    ui.add_space(8.0);

    // Proportional phase timeline strip
    let bar_size = Vec2::new(avail_w, 10.0);
    let (bar_rect, _) = ui.allocate_exact_size(bar_size, Sense::hover());
    if ui.is_rect_visible(bar_rect) {
        let painter = ui.painter();
        painter.rect(bar_rect, 0.0, t.surface_2, Stroke::new(1.0_f32, t.border));
        let total_ms = session.tracked_ms(end_ms).max(1) as f32;
        let mut cursor_x = bar_rect.min.x + 1.0;
        let inner_w = (bar_rect.width() - 2.0).max(1.0);

        for (idx, seg) in session.segments().iter().enumerate() {
            // Minimum-width segments can use up the strip before the end of
            // a long session. Don't pile zero-width bars on the final divider.
            if cursor_x >= bar_rect.max.x - 1.0 {
                // Each divider still contributes to edge antialiasing.
                // Reuse the vertices and preserve the original draw order.
                let edge = Shape::vline(cursor_x, bar_rect.shrink(1.).y_range(), (1., t.bg));
                let mut mesh = egui::Mesh::default();
                tessellator(ui).tessellate_shape(edge, &mut mesh);
                mesh.indices = mesh.indices.repeat(session.segments().len() - idx);
                painter.add(mesh);
                break;
            }
            let seg_end = seg.end_ms.unwrap_or(end_ms);
            let frac = ((seg_end - seg.start_ms).max(0) as f32) / total_ms;
            let seg_w = (frac * inner_w).max(2.0);
            let x2 = (cursor_x + seg_w).min(bar_rect.max.x - 1.0);
            let col = match seg.kind {
                SegmentKind::Work => t.primary,
                SegmentKind::Wait => t.wait,
                SegmentKind::Break => t.secondary,
                SegmentKind::Interrupt => t.danger,
                SegmentKind::BreakInterrupt => t.wait,
            };
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(cursor_x, bar_rect.min.y + 1.0),
                    Pos2::new(x2, bar_rect.max.y - 1.0),
                ),
                0.0,
                col,
            );
            if idx > 0 {
                painter.line_segment(
                    [
                        Pos2::new(cursor_x, bar_rect.min.y + 1.0),
                        Pos2::new(cursor_x, bar_rect.max.y - 1.0),
                    ],
                    Stroke::new(1.0_f32, t.bg),
                );
            }
            cursor_x = x2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ActiveSession, AppConfig, BreakKind};

    #[test]
    fn hover_samples_use_tracked_time_across_zero_length_segments_and_stopped_gaps() {
        let mut s = ActiveSession::start(0);
        s.request_break(BreakKind::Short, &AppConfig::default(), 1_000);
        s.skip_wait(1_000);
        s.start_interrupt(2_000);
        s.end_interrupt(3_000);
        let mut s = ActiveSession::resume(s.finish(4_000), 40_000);
        s.start_interrupt(41_000);
        let points = build_series(&s.record, 42_000);
        assert_eq!(sample_series(&points, 0.), (0., 0., 0., 0.));
        assert_eq!(sample_series(&points, 1.), (1., 0., 0., 0.));
        assert_eq!(sample_series(&points, 2.5), (1., 1., 0., 0.5));
        assert_eq!(sample_series(&points, 4.5), (1.5, 2., 0., 1.));
        assert_eq!(sample_series(&points, 10.), (2., 2., 1., 1.));
    }
}

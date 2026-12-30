use crate::model::ThemePreset;
use crate::theme::{display_font, lerp_color, mono_font, with_alpha, Palette};
use egui::{Align2, Color32, Id, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};

/// Paints a subtle Night City tactical HUD backdrop (micro-grid + silky ambient top-accent wash).
pub(super) fn paint_hud_backdrop(ui: &Ui, t: &Palette, accent: Color32) {
    if !ui.is_visible() {
        return;
    }
    let rect = ui.max_rect();
    let painter = ui.painter();

    // Silky smooth top ambient wash (36 thin strips, quadratic falloff, zero visible banding)
    let steps = 36;
    let strip_h = 3.5;
    for i in 0..steps {
        let frac = i as f32 / steps as f32;
        let falloff = (1.0 - frac).powi(2);
        let alpha = (falloff * 11.0).round() as u8;
        if alpha == 0 {
            continue;
        }
        let y0 = rect.min.y + i as f32 * strip_h;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.min.x, y0),
                Pos2::new(rect.max.x, y0 + strip_h + 0.5),
            ),
            0.0,
            with_alpha(accent, alpha),
        );
    }

    // The grid usually spans hundreds of identical, static rectangles.
    // Keep one mesh with the same edge antialiasing as egui's rect_filled.
    let key = (
        rect,
        painter.clip_rect(),
        with_alpha(t.border_bright, 34),
        ui.ctx().pixels_per_point(),
        ui.ctx().tessellation_options(|o| *o),
    );
    let id = Id::new("cyberpunk.grid");
    let cacheable = ui.is_enabled() && painter.opacity() == 1.;
    if cacheable {
        if let Some(grid) = ui.ctx().data(|d| d.get_temp::<DotGrid>(id)) {
            if grid.key == key {
                painter.add(grid.mesh);
                return;
            }
        }
    }
    let (_, clip, dot_col, pixels_per_point, options) = key;
    let mut tessellator = egui::epaint::Tessellator::new(pixels_per_point, options, [0, 0], vec![]);
    tessellator.set_clip_rect(clip);
    let mut mesh = egui::Mesh::default();
    let step = 28.0;
    let mut y = rect.min.y + 18.0;
    while y < rect.max.y {
        let mut x = rect.min.x + 18.0;
        while x < rect.max.x {
            let dot = egui::epaint::RectShape::filled(
                Rect::from_center_size(Pos2::new(x, y), Vec2::splat(1.25)),
                0.0,
                dot_col,
            );
            if cacheable {
                tessellator.tessellate_rect(&dot, &mut mesh);
            } else {
                painter.add(dot);
            }
            x += step;
        }
        y += step;
    }
    if cacheable {
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                id,
                DotGrid {
                    key,
                    mesh: mesh.clone(),
                },
            )
        });
        painter.add(mesh);
    }
}

#[derive(Clone)]
struct DotGrid {
    key: (Rect, Rect, Color32, f32, egui::epaint::TessellationOptions),
    mesh: egui::Mesh,
}

/// Draws a chamfered Cyberpunk 2077 panel with exact outer size so columns align flush.
pub(super) fn cyber_panel_sized<R>(
    ui: &mut Ui,
    t: &Palette,
    size: Vec2,
    accent: Color32,
    sweep_t: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();

    // Panel body with bottom-right chamfer
    let notch = 14.0;
    let body_pts = vec![
        rect.min,
        Pos2::new(rect.max.x, rect.min.y),
        Pos2::new(rect.max.x, rect.max.y - notch),
        Pos2::new(rect.max.x - notch, rect.max.y),
        Pos2::new(rect.min.x, rect.max.y),
    ];
    painter.add(Shape::convex_polygon(
        body_pts,
        t.surface,
        Stroke::new(1.0_f32, t.border),
    ));

    // Subtle inner top glow under the accent rail
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(rect.min.x + 1.0, rect.min.y + 3.0),
            Pos2::new(rect.max.x - 1.0, rect.min.y + 12.0),
        ),
        0.0,
        with_alpha(accent, 14),
    );

    // Top accent rail
    painter.rect_filled(
        Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + 3.0)),
        0.0,
        accent,
    );

    // Animated transition light sweep across the top rail
    if sweep_t > 0.0 && sweep_t < 1.0 {
        let sweep_w = (rect.width() * 0.28).max(60.0);
        let cx = rect.min.x + (rect.width() + sweep_w) * sweep_t - sweep_w * 0.5;
        let x0 = (cx - sweep_w * 0.5).max(rect.min.x);
        let x1 = (cx + sweep_w * 0.5).min(rect.max.x);
        if x1 > x0 {
            let alpha = ((1.0 - (sweep_t - 0.5).abs() * 2.0).clamp(0.0, 1.0) * 210.0) as u8;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x0, rect.min.y), Pos2::new(x1, rect.min.y + 3.0)),
                0.0,
                with_alpha(Color32::WHITE, alpha),
            );
        }
    }

    // Crisp corner reticle ticks
    let tick = 7.0;
    let tick_stroke = Stroke::new(1.25_f32, with_alpha(accent, 150));
    painter.line_segment(
        [
            Pos2::new(rect.min.x, rect.max.y - tick),
            Pos2::new(rect.min.x, rect.max.y),
        ],
        tick_stroke,
    );
    painter.line_segment(
        [
            Pos2::new(rect.min.x, rect.max.y),
            Pos2::new(rect.min.x + tick, rect.max.y),
        ],
        tick_stroke,
    );

    // Chamfer diagonal highlight
    painter.line_segment(
        [
            Pos2::new(rect.max.x, rect.max.y - notch),
            Pos2::new(rect.max.x - notch, rect.max.y),
        ],
        Stroke::new(1.25_f32, with_alpha(accent, 110)),
    );

    let pad = 16.0;
    let inner_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + pad, rect.min.y + pad + 8.0),
        Pos2::new(rect.max.x - pad, rect.max.y - pad),
    );

    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    child_ui.set_clip_rect(ui.clip_rect().intersect(inner_rect.expand(1.0)));
    add_contents(&mut child_ui)
}

/// Renders an animated chamfered Cyberpunk 2077 button with optional bottom-right HUD code tag.
pub(super) fn cyber_button(
    ui: &mut Ui,
    label: &str,
    code: Option<&str>,
    size: Vec2,
    [fill, text_color, edge_accent]: [Color32; 3],
    enabled: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        // Screen coordinates change every frame during a resize or scroll.
        // Keep a single animation per button instead of one per position.
        let hover_t = ui.ctx().animate_bool_with_time(
            response.id.with(("hover", label)),
            enabled && response.hovered(),
            0.12,
        );
        let press_t = ui.ctx().animate_bool_with_time(
            response.id.with(("press", label)),
            enabled && response.is_pointer_button_down_on(),
            0.06,
        );

        let painter = ui.painter();
        let base_bg = if !enabled {
            with_alpha(fill, 60)
        } else {
            let hovered = lerp_color(fill, Color32::WHITE, 0.10);
            let lit = lerp_color(fill, hovered, hover_t);
            lerp_color(lit, Color32::BLACK, press_t * 0.18)
        };

        let cut = (size.y * 0.24).clamp(6.0, 12.0);
        let pts = vec![
            rect.min,
            Pos2::new(rect.max.x, rect.min.y),
            Pos2::new(rect.max.x, rect.max.y - cut),
            Pos2::new(rect.max.x - cut, rect.max.y),
            Pos2::new(rect.min.x + cut, rect.max.y),
            Pos2::new(rect.min.x, rect.max.y - cut),
        ];

        // Subtle outer glow on hover
        if enabled && hover_t > 0.01 {
            let glow_stroke =
                Stroke::new(2.0_f32, with_alpha(edge_accent, (hover_t * 110.0) as u8));
            painter.add(Shape::closed_line(pts.clone(), glow_stroke));
        }

        let border_col = if enabled {
            lerp_color(with_alpha(edge_accent, 75), edge_accent, hover_t)
        } else {
            Color32::from_gray(55)
        };
        painter.add(Shape::convex_polygon(
            pts,
            base_bg,
            Stroke::new(1.0_f32, border_col),
        ));

        // Right-edge neon accent bar (thickens slightly on hover)
        let bar_w = 3.0 + hover_t * 1.5;
        painter.line_segment(
            [
                Pos2::new(rect.max.x - bar_w * 0.5, rect.min.y + 1.0),
                Pos2::new(rect.max.x - bar_w * 0.5, rect.max.y - cut),
            ],
            Stroke::new(
                bar_w,
                if enabled {
                    edge_accent
                } else {
                    Color32::from_gray(80)
                },
            ),
        );

        let fg = if enabled {
            text_color
        } else {
            with_alpha(text_color, 95)
        };

        let font_size = if size.y >= 48.0 {
            17.5
        } else if size.y >= 36.0 {
            14.0
        } else {
            12.0
        };

        let show_tag = code.is_some() && size.y >= 40.0;
        let text_pos = if show_tag {
            Pos2::new(rect.center().x, rect.center().y - 4.5 + press_t * 1.0)
        } else {
            Pos2::new(rect.center().x, rect.center().y + press_t * 1.0)
        };

        painter.text(
            text_pos,
            Align2::CENTER_CENTER,
            label,
            display_font(font_size),
            fg,
        );

        if let Some(tag) = code {
            if show_tag {
                painter.text(
                    Pos2::new(rect.max.x - cut - 5.0, rect.max.y - 3.5),
                    Align2::RIGHT_BOTTOM,
                    tag,
                    mono_font(9.0),
                    with_alpha(fg, 175),
                );
            }
        }
    }

    response
}

/// Renders an animated Cyberpunk break-request card with exact dimensions and zero text collision.
pub(super) fn cyber_break_card(
    ui: &mut Ui,
    t: &Palette,
    size: Vec2,
    [title, subtitle, code]: [&str; 3],
    is_queued: bool,
    enabled: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let hover_t = ui.ctx().animate_bool_with_time(
            Id::new(("cyber_brk", code)),
            enabled && response.hovered(),
            0.12,
        );

        let painter = ui.painter();
        let bg = if is_queued {
            with_alpha(t.wait, 32)
        } else if enabled {
            lerp_color(t.surface_2, Color32::from_rgb(24, 38, 52), hover_t)
        } else {
            with_alpha(t.surface_2, 140)
        };

        let border_col = if is_queued {
            t.wait
        } else if enabled {
            lerp_color(t.border, t.secondary, hover_t)
        } else {
            with_alpha(t.border, 120)
        };

        let left_bar = if is_queued {
            t.wait
        } else if enabled {
            lerp_color(t.secondary, t.primary, hover_t)
        } else {
            t.border
        };

        let notch = 10.0;
        let pts = vec![
            rect.min,
            Pos2::new(rect.max.x, rect.min.y),
            Pos2::new(rect.max.x, rect.max.y - notch),
            Pos2::new(rect.max.x - notch, rect.max.y),
            Pos2::new(rect.min.x, rect.max.y),
        ];
        painter.add(Shape::convex_polygon(
            pts,
            bg,
            Stroke::new(1.0_f32, border_col),
        ));

        // Left accent stripe
        let bar_w = 4.0 + hover_t * 1.5;
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.min.x + bar_w, rect.max.y)),
            0.0,
            left_bar,
        );

        let title_col = if is_queued {
            t.wait
        } else if enabled {
            t.primary
        } else {
            with_alpha(t.text_muted, 130)
        };

        // Top row: Title on left, HUD code tag on top-right (never collides with subtitle!)
        painter.text(
            Pos2::new(rect.min.x + 14.0, rect.min.y + 13.0),
            Align2::LEFT_TOP,
            title,
            display_font(16.0),
            title_col,
        );
        painter.text(
            Pos2::new(rect.max.x - 10.0, rect.min.y + 14.0),
            Align2::RIGHT_TOP,
            if is_queued { "QUEUED" } else { code },
            mono_font(9.5),
            if is_queued { t.wait } else { t.text_muted },
        );

        // Bottom row: Subtitle cleanly below title
        painter.text(
            Pos2::new(rect.min.x + 14.0, rect.max.y - 14.0),
            Align2::LEFT_BOTTOM,
            subtitle,
            mono_font(11.0),
            if enabled || is_queued {
                t.text_muted
            } else {
                with_alpha(t.text_muted, 115)
            },
        );
    }

    response
}

/// Paints a single KPI metric card with exact dimensions (guarantees vertical stack & zero overflow).
pub(super) fn cyber_kpi_card(
    ui: &mut Ui,
    t: &Palette,
    size: Vec2,
    label: &str,
    value: &str,
    sub: &str,
    [value_col, left_col]: [Color32; 2],
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();

    painter.rect(rect, 0.0, t.surface_deep, Stroke::new(1.0_f32, t.border));
    painter.rect_filled(
        Rect::from_min_max(rect.min, Pos2::new(rect.min.x + 3.0, rect.max.y)),
        0.0,
        left_col,
    );

    let x = rect.min.x + 11.0;
    painter.text(
        Pos2::new(x, rect.min.y + 8.0),
        Align2::LEFT_TOP,
        label,
        mono_font(9.5),
        t.text_muted,
    );
    painter.text(
        Pos2::new(x, rect.center().y + 1.0),
        Align2::LEFT_CENTER,
        value,
        mono_font(16.0),
        value_col,
    );
    painter.text(
        Pos2::new(x, rect.max.y - 7.0),
        Align2::LEFT_BOTTOM,
        sub,
        mono_font(9.5),
        with_alpha(t.text_muted, 200),
    );
}

/// Renders a clickable Cyberpunk color theme swatch card for the Config modal.
pub(super) fn cyber_theme_swatch(
    ui: &mut Ui,
    active_theme: &Palette,
    preset: ThemePreset,
    selected: bool,
    size: Vec2,
) -> Response {
    let preview = super::palette(preset);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let border_col = if selected {
            preview.primary
        } else if response.hovered() {
            active_theme.secondary
        } else {
            active_theme.border
        };

        let bg = if selected {
            preview.surface_2
        } else {
            preview.surface
        };

        p.rect(
            rect,
            0.0,
            bg,
            Stroke::new(if selected { 1.5 } else { 1.0_f32 }, border_col),
        );

        // Left vertical accent stripe in preview's primary color
        p.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.min.x + 3.5, rect.max.y)),
            0.0,
            preview.primary,
        );

        // Top row: Theme label & code
        p.text(
            Pos2::new(rect.min.x + 10.0, rect.min.y + 7.0),
            Align2::LEFT_TOP,
            preset.label(),
            display_font(12.5),
            if selected {
                preview.primary
            } else {
                preview.text
            },
        );
        p.text(
            Pos2::new(rect.max.x - 8.0, rect.min.y + 8.0),
            Align2::RIGHT_TOP,
            if selected { "ACTIVE" } else { preset.code() },
            mono_font(8.5),
            if selected {
                preview.secondary
            } else {
                preview.text_muted
            },
        );

        // Bottom row: 4 neon color chips (primary, secondary, wait, interrupt)
        let chip_y = rect.max.y - 13.0;
        let chip_h = 7.0;
        let chip_w = 26.0;
        let colors = [
            preview.primary,
            preview.secondary,
            preview.wait,
            preview.danger,
        ];
        for (i, col) in colors.iter().enumerate() {
            let cx = rect.min.x + 10.0 + i as f32 * (chip_w + 5.0);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(cx, chip_y), Vec2::new(chip_w, chip_h)),
                0.0,
                *col,
            );
        }
    }

    response
}

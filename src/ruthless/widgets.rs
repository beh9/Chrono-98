//! Recessed screens, status lamps and an individually lit seven-segment display.
use super::{mix, rgb, with_alpha, Color};
use egui::{vec2, Align2, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke};

pub(super) fn gradient(p: &Painter, r: Rect, top: Color, bottom: Color) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.right_bottom(), bottom);
    mesh.colored_vertex(r.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(mesh);
}

pub(super) fn shadow_text(
    p: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    fg: Color,
) {
    p.text(pos + vec2(1., 2.), align, text, font.clone(), Color::BLACK);
    p.text(pos, align, text, font, fg);
}

pub(super) fn lamp(p: &Painter, pos: Pos2, col: Color, lit: bool) {
    p.circle_filled(pos + vec2(0., 1.), 5., rgb(0x5c5850));
    p.circle_filled(pos, 5., Color::BLACK);
    if lit {
        p.circle_filled(pos, 7., with_alpha(col, 38));
    }
    p.circle_filled(
        pos,
        3.3,
        if lit {
            col
        } else {
            mix(col, Color::BLACK, 0.55)
        },
    );
    p.circle_filled(pos - vec2(1., 1.), 1., if lit { Color::WHITE } else { col });
}

const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

pub(super) fn digits(p: &Painter, rect: Rect, time: &str, light: Color) {
    // Units in the reference cell are 48 x 84. Use the same pitch for all
    // numbers, so the display stays put across 09 -> 10 and 59 -> 00.
    let width = time
        .bytes()
        .map(|b| if b == b':' { 26. } else { 56. })
        .sum::<f32>()
        - 8.;
    let s = (rect.width() / width).min(rect.height() / 84.);
    let mut origin = rect.center() - vec2(width, 84.) * (s * 0.5);
    for ch in time.bytes() {
        if ch == b':' {
            for y in [27., 57.] {
                let r = Rect::from_center_size(origin + vec2(9., y) * s, vec2(8., 8.) * s);
                p.rect_filled(r.expand(2.), 1., with_alpha(light, 25));
                p.rect_filled(r, 0., light);
            }
            origin.x += 26. * s;
            continue;
        }
        let mask = DIGITS[(ch - b'0') as usize];
        for (i, (x, y, vert)) in [
            (24., 4., false),
            (44., 23., true),
            (44., 61., true),
            (24., 80., false),
            (4., 61., true),
            (4., 23., true),
            (24., 42., false),
        ]
        .into_iter()
        .enumerate()
        {
            let length = if vert { 18. } else { 19. };
            let c = origin + vec2(x, y) * s;
            let u = if vert { vec2(0., s) } else { vec2(s, 0.) };
            let v = u.rot90();
            let vertices = [
                c - u * length,
                c - u * (length - 4.) - v * 4.,
                c + u * (length - 4.) - v * 4.,
                c + u * length,
                c + u * (length - 4.) + v * 4.,
                c - u * (length - 4.) + v * 4.,
            ];
            let lit = mask & (1 << i) != 0;
            if lit && s > 0.6 {
                p.line_segment(
                    [c - u * (length - 5.), c + u * (length - 5.)],
                    (14. * s, with_alpha(light, 21)),
                );
            }
            let col = if lit { light } else { with_alpha(light, 20) };
            p.add(Shape::convex_polygon(vertices.to_vec(), col, Stroke::NONE));
            if lit && s > 0.6 {
                p.line_segment(
                    [vertices[4], vertices[5]],
                    (1., Color::from_white_alpha(134)),
                );
            }
        }
        origin.x += 56. * s;
    }
}

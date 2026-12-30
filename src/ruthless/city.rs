//! A pixel panorama for the session clock. The backdrop and ground are baked once;
//! the offices, upgrade effect and lights are drawn over it.
use super::{art, cached_texture, rgb, ArtKey, Skin};
use crate::model::Corporation;
use crate::theme::{lerp_color as mix, with_alpha};
use egui::{pos2, vec2, Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions};

// Leave enough skyline in the wings for a wide window without cropping the HQ.
const WIDTH: usize = 816;
const HEIGHT: usize = 242;
const QUAY: usize = 166;
const SKY: [usize; 2] = [WIDTH, HEIGHT];
const SUN: (i32, i32) = (269, 85);
// The market grid advances 30 pixels across for every 22 pixels down.
// Keep the tile, foundation, bridges and site centres on that same projection.
const TILE_W: i32 = 60;
const TILE_H: i32 = 44;
const fn rise(dx: i32) -> i32 {
    (dx * TILE_H + TILE_W / 2) / TILE_W
}

// Give HQ more prominence than its satellite offices. The scale applies
// equally to each site's building, tile and foundation.
const HQ: (i32, i32, f32) = (458, 132, 2.0);
const SPAN: i32 = 75;
const SITES: [(i32, i32, f32); 3] = [
    HQ,
    (HQ.0 - SPAN, HQ.1 + rise(SPAN), 1.4),
    (HQ.0 + SPAN, HQ.1 + rise(SPAN), 1.4),
];

pub(super) const TICK_MS: u64 = 100;
// Raise the scaffold, play one welding cycle, then take it down.
const BEGIN: &[u8] = include_bytes!("../../assets/ruthless/city/Anim Build Depart begin (5,2).png");
const WELD: &[u8] = include_bytes!("../../assets/ruthless/city/Anim Build Depart loop (5,3).png");
const END: &[u8] = include_bytes!("../../assets/ruthless/city/Anim Build Depart  End (5,2).png");
const DURATION_MS: u64 = (10 + 15 + 10) * TICK_MS;

#[derive(Clone, Copy)]
pub(super) struct Growth {
    site: usize,
    previous_level: usize,
    started: f64,
    elapsed_ms: u64,
}

impl Growth {
    pub(super) fn start(
        previous: i64,
        work_ms: i64,
        upgrades_ms: [i64; 4],
        now: f64,
    ) -> Option<Self> {
        let milestone = upgrades_ms
            .iter()
            .rposition(|&threshold| previous < threshold && threshold <= work_ms)?;
        let site = 1 + milestone % 2;
        Some(Self {
            site,
            previous_level: tower_levels(previous, upgrades_ms)[site],
            started: now,
            elapsed_ms: 0,
        })
    }

    // Use the existing city ticks. A delayed repaint skips ahead instead of
    // queuing frames, and a burst of pointer events cannot speed up playback.
    pub(super) fn advance(mut self, now: f64) -> Option<Self> {
        self.elapsed_ms = ((now - self.started) * 1000.).round() as u64;
        (self.elapsed_ms < DURATION_MS).then_some(self)
    }

    // The milestone is already earned. Change the sprite and status together
    // while the scaffold is fully assembled, halfway through the welding cycle.
    fn before_swap(self) -> bool {
        self.elapsed_ms < DURATION_MS / 2
    }

    pub(super) fn pending_label(self) -> Option<&'static str> {
        self.before_swap().then_some(if self.site == 1 {
            "Upgrading left office"
        } else {
            "Upgrading right office"
        })
    }

    fn visible_level(self, upgraded: usize) -> usize {
        if self.before_swap() {
            self.previous_level
        } else {
            upgraded
        }
    }

    fn paint(self, p: &Painter, tower: Rect) {
        // A 62 × 92 construction cell has one extra row above and below the tower.
        let dest = tower.expand2(vec2(0., tower.width() / 62.));
        if !p.clip_rect().intersects(dest) {
            return;
        }
        let frame = self.elapsed_ms / TICK_MS;
        let (name, bytes, frame, rows) = match frame {
            0..10 => ("Scaffold up", BEGIN, frame, 2.),
            10..25 => ("Scaffold welding", WELD, frame - 10, 3.),
            _ => ("Scaffold down", END, frame - 25, 2.),
        };
        let ctx = p.ctx();
        let sheet = cached_texture(ctx, ArtKey::Effect(name), || {
            super::load_png(ctx, name, bytes)
        });
        let cell = vec2(1. / 5., 1. / rows);
        let origin = vec2((frame % 5) as f32, (frame / 5) as f32) * cell;
        let uv = Rect::from_min_size(origin.to_pos2(), cell);
        p.image(sheet.id(), dest, uv, Color32::WHITE);
    }
}

fn site_rects(centre: Pos2, scale: f32) -> (Rect, Rect) {
    let tile = Rect::from_center_size(centre, vec2(TILE_W as f32, TILE_H as f32) * scale);
    // Pixel matching against the original board puts each 62 × 90 frame at
    // (−30, −66) from tile centre. Its left edge lines up with the 60 × 44 tile.
    let tower = Rect::from_min_size(
        tile.min - vec2(0., TILE_H as f32) * scale,
        vec2(62., 90.) * scale,
    );
    (tile, tower)
}

struct City {
    corporation: Corporation,
    name: &'static str,
    ground_name: &'static str,
    towers: &'static [u8],
    ground: &'static [u8],
    dusk: Color32,
    horizon: Color32,
    sun: Color32,
}

impl City {
    fn new(corp: Corporation) -> Self {
        // Each line pairs the original R16 art with a three-ink sunset.
        macro_rules! city {
            ($color:literal, $name:literal, $dusk:literal, $horizon:literal, $sun:literal) => {
                Self {
                    corporation: corp,
                    name: concat!("city towers ", $name),
                    ground_name: concat!("city ground ", $name),
                    towers: include_bytes!(concat!(
                        "../../assets/ruthless/city/blg ",
                        $color,
                        " ",
                        $name,
                        " (1,3).png"
                    )),
                    ground: include_bytes!(concat!(
                        "../../assets/ruthless/city/",
                        $color,
                        " sq line 100%.png"
                    )),
                    dusk: rgb($dusk),
                    horizon: rgb($horizon),
                    sun: rgb($sun),
                }
            };
        }
        use Corporation::*;
        match corp {
            Clockwork => city!("yellow", "clocks", 0x543353, 0xe97936, 0xfff6ae),
            Techno => city!("blue", "computer", 0x173874, 0x229bb7, 0xc1faff),
            Fire => city!("red", "fire", 0x681b36, 0xf04015, 0xffd572),
            Organic => city!("green", "eco", 0x135646, 0x84b54b, 0xfff8b9),
            Medieval => city!("purple", "medieval", 0x412374, 0xe15b97, 0xffedff),
            Industry => city!("orange", "rust", 0x583138, 0xc7581d, 0xffdc8c),
            Evil => city!("grey", "evil", 0x32284c, 0x8e3651, 0xfcb4ab),
            Startup => city!("brown", "start-up", 0x2a4051, 0xc58057, 0xffe2a0),
        }
    }
}

pub(super) fn paint(
    p: &Painter,
    rect: Rect,
    skin: &Skin,
    work_ms: i64,
    time: f32,
    upgrades_ms: [i64; 4],
    growth: Option<Growth>,
) {
    if !rect.is_positive() || !rect.intersects(p.clip_rect()) {
        return;
    }
    let p = p.with_clip_rect(rect);
    let (corp, accent) = (skin.id, skin.accent);
    let style = City::new(corp);
    let ctx = p.ctx();
    let id = egui::Id::new(("ruthless panorama", corp, accent));
    let panorama = cached_texture(ctx, ArtKey::Layout(id), || {
        ctx.load_texture(
            format!("{} skyline", style.name),
            panorama(&style, accent),
            TextureOptions::NEAREST,
        )
    });

    // Keep the moon and all three buildings in shot, including in a tall window.
    let scale = (rect.width() / 424.).min(rect.height() / HEIGHT as f32);
    let size = vec2(WIDTH as f32, HEIGHT as f32) * scale;
    let frame = Rect::from_center_size(rect.center_bottom() - vec2(0., size.y / 2.), size);
    let point = |x, y| frame.left_top() + vec2(x, y) * scale;
    let full = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    paint_margins(&p, rect, frame, &panorama, style.sun);
    p.image(panorama.id(), frame, full, Color32::WHITE);
    if time > 0. {
        ambient_lights(&p, frame, style.sun, time);
    }

    let towers = art(ctx, style.name, style.towers);
    let ground = art(ctx, style.ground_name, style.ground);
    let levels = tower_levels(work_ms, upgrades_ms);
    for (index, ((x, y, size), level)) in SITES.into_iter().zip(levels).enumerate() {
        let (tile, dest) = site_rects(point(x as f32, y as f32), size * scale);
        p.image(ground, tile, full, Color32::WHITE);
        let construction = growth.filter(|effect| effect.site == index);
        let level = construction.map_or(level, |effect| effect.visible_level(level));
        // 62 x 90 frame, 1 px gutter around the edges and between frames.
        let top = (1 + level * 91) as f32;
        let uv = Rect::from_min_max(pos2(0., top / 274.), pos2(1., (top + 90.) / 274.));
        p.image(towers, dest, uv, Color32::WHITE);
        if let Some(effect) = construction {
            effect.paint(&p, dest);
        }
        if index == 0 && time > 0. {
            headquarters_lights(&p, dest, corp, accent, work_ms, time);
        }
    }
}

fn paint_margins(p: &Painter, rect: Rect, frame: Rect, panorama: &TextureHandle, sun: Color32) {
    if frame.top() > rect.top() + 0.5 {
        // Extend the night sky instead of stretching the towers.
        let scale = frame.height() / HEIGHT as f32;
        let sky = Rect::from_min_max(rect.min, pos2(rect.right(), frame.top()));
        p.rect_filled(sky, 0., rgb(0x070812));
        let mut dice = Dice(314);
        let count = ((sky.area() / (scale * scale * 958.)) as usize).min(128);
        for _ in 0..count {
            let u = dice.roll(1000) as f32 / 1000.;
            let v = dice.roll(1000) as f32 / 1000.;
            let star = sky.min + vec2(u, v) * sky.size();
            p.rect_filled(
                Rect::from_min_size(star, vec2(scale, scale)),
                0.,
                with_alpha(sun, 50 + dice.roll(140) as u8),
            );
        }
    } else if frame.left() > rect.left() + 0.5 {
        // Very wide windows get an extra strip of far skyline on either side.
        let edge = ((frame.left() - rect.left()) / frame.width()).min(0.15);
        let left = Rect::from_min_max(rect.min, frame.left_bottom());
        let right = Rect::from_min_max(frame.right_top(), rect.max);
        p.image(
            panorama.id(),
            left,
            Rect::from_min_max(pos2(edge, 0.), pos2(0., 1.)),
            Color32::WHITE,
        );
        p.image(
            panorama.id(),
            right,
            Rect::from_min_max(pos2(1., 0.), pos2(1. - edge, 1.)),
            Color32::WHITE,
        );
    }
}

// A navigation light above the rooftops and glints under the sun.
fn ambient_lights(p: &Painter, frame: Rect, sun: Color32, time: f32) {
    let scale = frame.height() / HEIGHT as f32;
    let point = |x, y| frame.left_top() + vec2(x, y) * scale;
    let x = (time * 12. + 198.).rem_euclid(WIDTH as f32).round();
    let y = (51. - x * 0.065).round();
    for i in 0..6 {
        let color = if i == 0 {
            Color32::WHITE
        } else {
            with_alpha(sun, 98 - i * 15)
        };
        p.rect_filled(
            Rect::from_min_size(point(x - i as f32, y), vec2(1., 1.) * scale),
            0.,
            color,
        );
    }
    for i in 0..18 {
        let t = i as f32;
        let x = SUN.0 as f32 + t.sin() * 28. + (time * 0.8 + t * 1.7).cos() * 8.;
        let a = 32. + 28. * (time * 2.1 + t * 9.).sin();
        p.rect_filled(
            Rect::from_min_size(
                point(x.round(), 175. + t * 3.5),
                vec2(7. + t * 0.4, 1.) * scale,
            ),
            0.,
            with_alpha(sun, a as u8),
        );
    }
}

// Draw in the tall sprite's native pixel coordinates. The original artwork
// stays untouched and the moving lights line up at every display density.
fn headquarters_lights(
    p: &Painter,
    dest: Rect,
    corp: Corporation,
    accent: Color32,
    work_ms: i64,
    time: f32,
) {
    let pixel = dest.width() / 62.;
    let at = |x, y| dest.min + vec2(x, y) * pixel;
    let light = |x, y, w, h, color| {
        p.rect_filled(Rect::from_min_size(at(x, y), vec2(w, h) * pixel), 0., color);
    };
    match corp {
        Corporation::Clockwork => {
            // The red hand advances only with time spent working.
            let angle = (work_ms / 1000 % 60) as f32 * std::f32::consts::TAU / 60.;
            let center = at(40.5, 41.5);
            let end = center + vec2(angle.sin(), -angle.cos()) * 5.4 * pixel;
            p.line_segment([center, end], (0.65 * pixel, rgb(0xba1721)));
        }
        Corporation::Techno => {
            for i in 0..6 {
                let h = 3. + (2. * (time * 3. + 2.5 * i as f32).sin()).round();
                light(28. + 2. * i as f32, 29. - h, 1., h, accent);
            }
        }
        Corporation::Fire => {
            for i in 0..12 {
                let t = i as f32;
                let age = (time * 0.29 + t * 0.34).fract();
                let x = if i % 2 == 0 { 13. } else { 47. };
                let x = x + 3. * (time + t).sin() + 5. * age;
                light(
                    x,
                    68. - 63. * age,
                    1.,
                    1.5,
                    with_alpha(rgb(0xffcd69), (218. * (1. - age)) as u8),
                );
            }
        }
        Corporation::Organic => {
            // Fireflies over the glasshouses.
            for i in 0..7 {
                let t = time * 0.5 + i as f32 * 2.6;
                let x = 29. + 23. * t.cos();
                let y = 12. + 9. * (t * 2.3).sin();
                light(
                    x,
                    y,
                    1.,
                    1.,
                    with_alpha(rgb(0xecff97), (134. + 115. * (2.8 * t).sin()) as u8),
                );
            }
        }
        Corporation::Industry => {
            for i in 0..12 {
                let age = (time * 0.39 + i as f32 / 12.).fract();
                let span = 3. + 9. * age;
                light(
                    29. + 25. * age.powi(2),
                    9. - 9. * age,
                    span,
                    1.5,
                    Color32::from_white_alpha((17. * (1. - age)) as u8),
                );
            }
        }
        Corporation::Startup => {
            for (i, (x, y)) in [(19., 30.), (22., 42.), (26., 35.), (22., 51.), (19., 57.)]
                .into_iter()
                .enumerate()
            {
                let intensity = (time * 0.64 + i as f32 * 2.7).sin().max(0.);
                light(
                    x,
                    y,
                    1.5,
                    3.,
                    with_alpha(rgb(0xffdb77), (210. * intensity) as u8),
                );
            }
        }
        Corporation::Medieval | Corporation::Evil => {
            // A cross of light in the stained glass or at the pyramid's apex.
            let y = if corp == Corporation::Evil { 9. } else { 33. };
            let glint = (time * 1.4).sin().max(0.).powi(4);
            let c = with_alpha(accent, (205. * glint) as u8);
            light(30., y - 2., 1., 5., c);
            light(28., y, 5., 1., c);
        }
    }
}

// Both the countdown and the satellite sprites use the same cumulative work
// milestones, even when a saved configuration is edited mid-session.
fn pending_upgrades(work_ms: i64, upgrades_ms: [i64; 4]) -> impl Iterator<Item = i64> {
    upgrades_ms
        .into_iter()
        .map(move |threshold| threshold - work_ms.max(0))
        .filter(|&remaining| remaining > 0)
}

pub(super) fn next_upgrade(work_ms: i64, upgrades_ms: [i64; 4]) -> Option<i64> {
    pending_upgrades(work_ms, upgrades_ms).min()
}

fn tower_levels(work_ms: i64, upgrades_ms: [i64; 4]) -> [usize; 3] {
    let growth = upgrades_ms.len() - pending_upgrades(work_ms, upgrades_ms).count();
    [2, growth.div_ceil(2), growth / 2]
}

// A repeatable skyline, never randomised on repaint.
struct Dice(u32);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.0 as u64 * sides as u64) >> 32) as usize
    }
}

fn panorama(style: &City, accent: Color32) -> ColorImage {
    let night = rgb(0x070812);
    let mut image = ColorImage::new(SKY, night);
    let mut dice = Dice(u32::from_le_bytes(style.dusk.to_array()));
    for y in 0..QUAY {
        let sky = if y < 72 {
            mix(night, style.dusk, y as f32 / 72.)
        } else {
            mix(style.dusk, style.horizon, (y - 72) as f32 / 65.)
        };
        let dy = y as i32 - SUN.1;
        for x in 0..WIDTH {
            let dx = x as i32 - SUN.0;
            let d = (dx * dx + dy * dy) as f32;
            let haze = (1. - d.sqrt() / 185.).max(0.).powi(2) * (y as f32 / 50.).min(1.);
            let mut color = mix(sky, style.horizon, haze);
            color = mix(color, style.sun, 0.58 * haze);
            if y < 65 && dice.roll(520) == 0 {
                color = mix(color, style.sun, 0.40 + dice.roll(50) as f32 / 100.);
            }
            if d <= 44_f32.powi(2) {
                color = mix(style.sun, style.horizon, (dy + 28) as f32 / 106.);
                if style.corporation == Corporation::Evil && d < 39_f32.powi(2) {
                    color = mix(night, style.dusk, d / 2000.);
                }
            }
            image[(x, y)] = color;
        }
    }
    // Wind-swept banks of illuminated cloud.
    for _ in 0..185 {
        let y = 26 + dice.roll(100);
        let x = dice.roll(WIDTH);
        let width = 7 + dice.roll(102);
        let color = if dice.roll(5) == 0 {
            style.sun
        } else {
            style.dusk
        };
        for row in 0..1 + dice.roll(3) {
            let shift = dice.roll(25);
            for u in x + shift..(x + shift + width).min(WIDTH) {
                let c = &mut image[(u, y + row)];
                *c = mix(*c, color, 0.13);
            }
        }
    }
    for layer in 0..3 {
        skyline(&mut image, &mut dice, style, accent, layer);
    }

    // Broken reflections of windows and sky in the harbour.
    for y in QUAY..HEIGHT {
        let distance = y - QUAY;
        let mut offset = 0;
        let mut ripple = 0.;
        let mut wave = 0;
        for x in 0..WIDTH {
            if dice.roll(6) == 0 {
                offset = dice.roll(5 + distance / 3) as i32 - 2 - distance as i32 / 6;
                ripple = dice.roll(52) as f32 / 100.;
                wave = dice.roll(13);
            }
            let u = (x as i32 + offset).clamp(0, WIDTH as i32 - 1) as usize;
            let v = QUAY - 1 - distance * 2 - wave;
            let reflection = image[(u, v)];
            let glow = 1. - (x as f32 - SUN.0 as f32).abs() / 48.;
            let reflection = mix(reflection, style.sun, glow * ripple);
            image[(x, y)] = mix(
                night,
                reflection,
                0.51 + ripple * 0.48 - distance as f32 * 0.006,
            );
        }
    }
    for (x, y, size) in SITES {
        platform(&mut image, &mut dice, x, y, size, accent);
    }
    bridges(&mut image, accent);
    image
}

fn skyline(image: &mut ColorImage, dice: &mut Dice, city: &City, accent: Color32, layer: usize) {
    let mut left = 0;
    let shadow = mix(rgb(0x080917), city.dusk, [0.79, 0.43, 0.15][layer]);
    let mut index = 0;
    while left < WIDTH {
        let width = 6 + layer * 6 + dice.roll(14 + 5 * layer);
        let right = (left + width).min(WIDTH);
        let centre = (left + right) / 2;
        let tall = centre.abs_diff(SUN.0 as usize) > 70 && index % 4 == 0;
        let h = [55, 39, 12][layer] + dice.roll(32) + if tall { 35 + layer * 7 } else { 0 };
        let base = QUAY - h;
        let lit = mix(shadow, city.horizon, [0.35, 0.13, 0.05][layer]);
        let hue = if dice.roll(3) == 0 { accent } else { city.sun };
        if tall {
            for y in base - 23..base {
                image[(centre, y)] = shadow;
            }
            image[(centre, base - 23)] = rgb(0xff684f);
        }
        let step = dice.roll(9);
        let neon = dice.roll(4) == 0;
        for y in base - step..QUAY {
            let illuminated = dice.roll(5) != 0;
            for x in left..right {
                if y < base && x.abs_diff(centre) > width / 4 {
                    continue;
                }
                let side = if centre < SUN.0 as usize {
                    x > centre
                } else {
                    x < centre
                };
                let mut c = if side { lit } else { shadow };
                if neon && x == left + 2 && y > base && y < base + h / 2 {
                    c = mix(c, hue, 0.57);
                } else if y > base
                    && y % 4 == 0
                    && (x - left) % 3 != 0
                    && illuminated
                    && dice.roll(3) == 0
                {
                    c = mix(c, hue, 0.20 + dice.roll(55) as f32 / 100.);
                }
                image[(x, y)] = c;
            }
        }
        index += 1;
        left = right + dice.roll(4);
    }
}

// Diamond-shaped office foundations, complete with lit floor strips and a cornice.
fn platform(image: &mut ColorImage, dice: &mut Dice, x: i32, y: i32, size: f32, accent: Color32) {
    let radius = (TILE_W as f32 * 0.5 * size).round() as i32 + 3;
    for dx in -radius..=radius {
        let edge = rise(radius - dx.abs());
        // Extend pilings down into broken slivers of reflected light.
        for dy in edge + 18..(HEIGHT as i32 - y) {
            let v = (dy - edge - 18) as f32 / 30.;
            let c = &mut image[((x + dx) as usize, (y + dy) as usize)];
            *c = mix(*c, rgb(0x080711), 1. - v);
            if dice.roll(6) == 0 {
                *c = mix(*c, accent, (1. - v) * 0.27);
            }
        }
        for dy in -edge..=edge + 18 {
            let floor = dy - edge;
            let mut c = if dx < 0 { rgb(0x231f2c) } else { rgb(0x0b0914) };
            if floor < 0 {
                c = rgb(0x241e25);
            }
            if floor == 0 || floor == 3 || floor == 16 {
                c = mix(c, accent, if floor == 0 { 0.96 } else { 0.38 });
            } else if (5..15).contains(&floor) && floor % 4 < 2 && dx % 4 != 0 {
                c = mix(c, accent, if dx < 0 { 0.36 } else { 0.19 });
            }
            if floor > 1 && dx % 11 == 0 {
                c = rgb(0x070611);
            }
            image[((x + dx) as usize, (y + dy) as usize)] = c;
        }
    }
}

// Two elevated routes connect the satellite offices with HQ and then the shore.
fn bridges(image: &mut ColorImage, accent: Color32) {
    let (x, y, _) = HQ;
    let shoreline = 2 * SPAN - 27;
    for direction in [-1, 1] {
        for dx in 25..shoreline {
            // Follow one grid axis out to the office, then the other back
            // towards the waterfront. The decks end under the platforms.
            let offset = (dx - SPAN).abs();
            if offset < 23 {
                continue;
            }
            let u = (x + direction * dx) as usize;
            let v = (y + rise(SPAN - offset)) as usize;
            if dx % 24 < 4 {
                for row in v..v + 19 {
                    image[(u, row)] = rgb(0x0b0a17);
                }
            }
            for level in 0..15 {
                let mut c = match level {
                    0 | 7 => mix(rgb(0x1f1c24), accent, 0.5),
                    2..=5 => rgb(0x49424a),
                    10 if dx % 6 < 3 => accent,
                    _ => rgb(0x0b0a17),
                };
                if dx % 17 == 0 && level < 3 {
                    c = rgb(0xfff5bf);
                }
                if dx > shoreline - 13 {
                    let t = (dx - (shoreline - 13)) as f32 / 13.;
                    c = mix(c, image[(u, v + level - 4)], t);
                }
                image[(u, v + level - 4)] = c;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_follow_the_original_board_projection_and_sprite_anchors() {
        assert_eq!(rise(30), 22);
        for (x, y, scale) in SITES {
            assert_eq!((x - HQ.0).abs() * 22, (y - HQ.1) * 30);
            let centre = pos2(x as f32, y as f32);
            let (tile, tower) = site_rects(centre, scale);
            assert!((tile.size() - vec2(60., 44.) * scale).length() < 0.001);
            assert!((tower.size() - vec2(62., 90.) * scale).length() < 0.001);
            assert!((tile.min - centre + vec2(30., 22.) * scale).length() < 0.001);
            assert!((tower.min - centre + vec2(30., 66.) * scale).length() < 0.001);
            assert!(tower.top() >= 0. && tile.bottom() + 18. < HEIGHT as f32);
        }
    }

    #[test]
    fn all_districts_have_three_populated_frames_and_a_tile() {
        for corp in Corporation::ALL {
            let city = City::new(corp);
            let tile = eframe::icon_data::from_png_bytes(city.ground).unwrap();
            assert_eq!((tile.width, tile.height), (60, 44), "{corp:?}");
            let towers = eframe::icon_data::from_png_bytes(city.towers).unwrap();
            assert_eq!((towers.width, towers.height), (62, 274), "{corp:?}");
            for level in 0..3 {
                let start = 4 * 62 * (1 + 91 * level);
                let frame = &towers.rgba[start..start + 4 * 62 * 90];
                let (pixels, _) = frame.as_chunks::<4>();
                assert!(pixels.iter().any(|px| px[3] != 0), "{corp:?} frame {level}");
            }
        }
    }

    #[test]
    fn satellite_offices_grow_alternately_and_stop_at_the_last_sprite() {
        let upgrades = crate::model::RuthlessSettings::default().upgrade_ms();
        assert_eq!(tower_levels(299_999, upgrades), [2, 0, 0]);
        assert_eq!(tower_levels(300_000, upgrades), [2, 1, 0]);
        assert_eq!(tower_levels(600_000, upgrades), [2, 1, 1]);
        assert_eq!(tower_levels(900_000, upgrades), [2, 2, 1]);
        assert_eq!(tower_levels(1_200_000, upgrades), [2, 2, 2]);
        assert_eq!(tower_levels(i64::MAX, upgrades), [2, 2, 2]);
    }

    #[test]
    fn each_office_changes_halfway_through_one_construction_cycle() {
        let schedule = [30_000, 75_000, 1_800_000, 5_400_000];
        for (ms, site) in schedule.into_iter().zip([1, 2, 1, 2]) {
            assert!(Growth::start(ms - 100, ms - 1, schedule, 0.).is_none());
            let effect = Growth::start(ms - 1, ms, schedule, 123.).unwrap();
            assert_eq!(effect.site, site);
            assert!(Growth::start(ms, ms + 100, schedule, 124.).is_none());
            let before = tower_levels(ms - 1, schedule)[site];
            let after = tower_levels(ms, schedule)[site];
            assert_eq!(after, before + 1);
            for elapsed in [0, 999, 1_000, 1_749, 1_750, 2_499, 2_500, 3_499] {
                let frame = effect.advance(123. + elapsed as f64 / 1000.).unwrap();
                let expected = if elapsed < 1_750 { before } else { after };
                assert_eq!(frame.visible_level(after), expected, "at {elapsed} ms");
            }
            assert!(effect.advance(126.5).is_none());
        }
    }

    #[test]
    fn custom_upgrade_countdown_and_sprites_change_together() {
        let schedule = [1, 12, 30, 90].map(|m| m * 60_000);
        assert_eq!(next_upgrade(59_999, schedule), Some(1));
        assert_eq!(tower_levels(59_999, schedule), [2, 0, 0]);
        assert_eq!(next_upgrade(60_000, schedule), Some(11 * 60_000));
        assert_eq!(tower_levels(60_000, schedule), [2, 1, 0]);
        assert_eq!(next_upgrade(30 * 60_000, schedule), Some(60 * 60_000));
        assert_eq!(tower_levels(30 * 60_000, schedule), [2, 2, 1]);
        assert_eq!(next_upgrade(90 * 60_000, schedule), None);
        assert_eq!(tower_levels(90 * 60_000, schedule), [2, 2, 2]);
    }
}

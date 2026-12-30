//! Optional, offline sprite packing. The application embeds only the finished sheets.
//! cargo run --locked --example prepare_ruthless_ui -- /path/to/decoded-pngs
use eframe::icon_data::{from_png_bytes, IconDataExt};
use egui::{Color32, ColorImage, IconData};
use std::{env, fs, path::Path};

fn read(root: &Path, name: &str) -> ColorImage {
    let bytes = fs::read(root.join(format!("{name}.png"))).unwrap();
    let image = from_png_bytes(&bytes).unwrap();
    ColorImage::from_rgba_unmultiplied([image.width as _, image.height as _], &image.rgba)
}

fn save(sheet: ColorImage, name: &str) {
    let icon = IconData {
        width: sheet.width() as _,
        height: sheet.height() as _,
        rgba: sheet
            .pixels
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect(),
    };
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ruthless/ui");
    fs::write(output.join(name), icon.to_png_bytes().unwrap()).unwrap();
}

// Keep the original phosphor texture and edge wear, but let the renderer supply
// the corporation colour. Preserve the lightest channel of each source pixel.
fn monochrome(p: Color32, gain: u8) -> Color32 {
    let v = p.r().max(p.g()).max(p.b()).saturating_mul(gain).min(p.a());
    Color32::from_rgba_premultiplied(v, v, v, p.a())
}

fn main() {
    let root = env::args_os()
        .nth(1)
        .expect("pass the decoded PNG directory");
    let read = |name: &str| read(Path::new(&root), name);
    let mut sheet = ColorImage::new([256, 256], Color32::TRANSPARENT);
    let keys = read("Btn dialog inside (1,4)");
    // Keep all four states. Omit the transparent padding and compress the
    // contrast of the bright variant so black type always has a light ground.
    for row in 0..4 {
        for y in 0..24 {
            for x in 0..104 {
                let g = keys[(4 + x, row * 35 + 5 + y)].g();
                let v = u16::from(g);
                let dark = (32 + v * 3 / 2).min(255) as u8;
                let bright = if (3..103).contains(&x) && (2..22).contains(&y) {
                    (202 + v / 2).min(255) as u8
                } else {
                    dark
                };
                sheet[(x, row * 24 + y)] = Color32::from_gray(dark);
                sheet[(104 + x, row * 24 + y)] = Color32::from_gray(bright);
            }
        }
    }

    let mut blit = |name, [dx, dy]: [usize; 2], [sx, sy, w, h]: [usize; 4], gain| {
        let source = read(name);
        for y in 0..h {
            for x in 0..w {
                sheet[(dx + x, dy + y)] = monochrome(source[(sx + x, sy + y)], gain);
            }
        }
    };
    blit("Check boxes(1,2)", [236, 0], [0, 0, 18, 44], 2);
    blit("Dialog UL Blue", [0, 96], [0, 0, 91, 59], 1);
    blit("Dialog UR Blue", [95, 96], [0, 0, 86, 89], 1);
    blit("Dialog LL Blue", [0, 155], [0, 0, 95, 66], 1);
    blit("Dialog LR Blue", [95, 185], [7, 7, 161, 71], 1);
    blit(
        "icon lay submit orders (1,5)",
        [202, 100],
        [0, 46, 45, 46],
        1,
    );
    sheet[(255, 0)] = Color32::WHITE;
    save(sheet, "Controls.png");

    // Only the medallion is needed. Start-up has no separate head button.
    let mut shell = ColorImage::new([256, 170], Color32::TRANSPARENT);
    for (index, name) in [
        "Clocks", "Computer", "Fire", "Eco", "Medieval", "Rust", "Evil", "Brown",
    ]
    .iter()
    .enumerate()
    {
        let (image, x0, y0) = if *name == "Brown" {
            (read("Dialog Face Brown"), 21, 6)
        } else {
            (read(&format!("Btn head {name} (1,4)")), 2, 2)
        };
        for y in 0..64 {
            for x in 0..64 {
                if (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2) <= 31 * 31 {
                    shell[(index % 4 * 64 + x, index / 4 * 64 + y)] = image[(x0 + x, y0 + y)];
                }
            }
        }
    }
    // Pack the rest of the masthead alongside the medallions so even a
    // full-width header only needs one sprite draw. Keep the slot's open
    // interior translucent over the brighter parts of a corporation banner.
    let slot = read("Shell scenario sm slot");
    for y in 0..35 {
        for x in 0..151 {
            let pixel = slot[(x, y)];
            shell[(x, y + 128)] = if pixel.a() == 0 && x >= 17 {
                Color32::from_black_alpha(220 - x as u8 / 3)
            } else {
                pixel
            };
        }
    }
    let arrows = read("Shell exec setup arrow (1,4)");
    for row in 0..4 {
        for y in 0..21 {
            for x in 0..28 {
                let dest = (152 + (row % 2) * 28 + x, 128 + (row / 2) * 21 + y);
                shell[dest] = monochrome(arrows[(x, row * 21 + y)], 2);
            }
        }
    }
    save(shell, "Shell controls.png");
}

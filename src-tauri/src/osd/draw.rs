//! The pop-up's look, drawn into a bitmap: a Windows 11 flyout in the theme's colours (the page's
//! pop-up, `Osd.tsx`, as Edge drew it before it was native) at 80% of its size: an icon, the value,
//! and a dot per stage (or profile) with the current one in the accent. Where there's no count, a
//! muted detail takes the dots' place ("Polling rate"). Picked in the pop-up lab (DECISIONS.md,
//! 2026-12-08).

use super::path;
use crate::hud::draw::{Bitmap, Canvas, Face, Fonts, TEXT_GAMMA, blur, circle, rounded, shifted};

/// Fluent's 20 px icons (`@fluentui/react-icons`), as the page showed them.
const TOP_SPEED: &str = "M10 2a8 8 0 0 1 5.44 13.87l-.08.06a.5.5 0 0 1-.6-.8l.25-.24a7 7 0 0 0 1.97-4.39h-1.5A.5.5 0 0 1 15 10c0-.27.2-.5.48-.5h1.5a7 7 0 0 0-6.48-6.48v1.5A.5.5 0 0 1 10 5c-.27 0-.5-.2-.5-.48v-1.5A7 7 0 0 0 5.42 4.7l1.06 1.06c.2.2.17.5-.02.7-.18.18-.5.2-.69.01L4.71 5.42A7 7 0 0 0 3.02 9.5h1.5c.27 0 .48.23.48.5s-.2.5-.48.5h-1.5c.12 1.7.85 3.24 1.97 4.39l.25.24.07.08a.5.5 0 0 1-.75.66A8 8 0 0 1 10 2m3.2 4.1a.5.5 0 0 1 .74.64l-.01.01-.02.04-.08.14a195 195 0 0 1-2.1 3.64l-.37.6q-.15.24-.3.39a1.5 1.5 0 0 1-2.12-2.12c.12-.12.46-.4.86-.72a153 153 0 0 1 3.23-2.5q.08-.05.12-.09l.04-.02";
const PULSE: &str = "M7 3a.5.5 0 0 1 .48.37l3.05 11.3 2.5-8.31a.5.5 0 0 1 .94-.04L15.35 10h2.15a.5.5 0 0 1 0 1H15a.5.5 0 0 1-.47-.32l-.98-2.62-2.57 8.58a.5.5 0 0 1-.96-.01L6.99 5.37l-1.5 5.27A.5.5 0 0 1 5 11H2.5a.5.5 0 0 1 0-1h2.12l1.9-6.64A.5.5 0 0 1 7 3";
const STACK: &str = "M2 5c0-1.1.9-2 2-2h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2zm2-1a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V5a1 1 0 0 0-1-1zm2 11a2 2 0 0 1-1.73-1H12a3 3 0 0 0 3-3V5.27c.6.34 1 .99 1 1.73v4a4 4 0 0 1-4 4zm2 2a2 2 0 0 1-1.73-1H12a5 5 0 0 0 5-5V7.27c.6.34 1 .99 1 1.73v2a6 6 0 0 1-6 6z";

/// Everything below at this much of its size, the pop-up's corners and rise too.
pub const SIZE: f32 = 0.8;

/// Sizes as the page had them, in pixels at 100%: its 44 px flyout with 16 px padding and 12 px gaps, Body 1
/// Strong for the value and Caption 1 for the detail, and 6 px dots 12 px apart.
const HEIGHT: f32 = 44.0;
const PAD: f32 = 16.0;
const GAP: f32 = 12.0;
const ICON: f32 = 20.0;
const RADIUS: f32 = 8.0;
const VALUE_PX: f32 = 14.0;
const DETAIL_PX: f32 = 12.0;
const DOT_R: f32 = 3.0;
const DOT_STEP: f32 = 12.0;
/// The dots that aren't current: the detail's grey, this see-through.
const DOT_ALPHA: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dpi,
    Polling,
    Profile,
}

/// What the pop-up says.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub kind: Kind,
    /// "1,600 DPI", "8K Hz", or the profile's name.
    pub title: String,
    /// "Stage 2", "Polling rate", "Profile 2": shown where there are no dots.
    pub detail: String,
    /// Which of how many, from 0: the stage, or the profile. Dots show where there's more than one.
    pub of: Option<(u8, u8)>,
}

/// The theme's colours, Fluent's web themes as the page had them.
#[derive(Clone, Copy, Debug)]
struct Palette {
    surface: [u8; 3],
    /// The hairline edge: black at this opacity.
    stroke: f32,
    fg1: [u8; 3],
    fg2: [u8; 3],
    fg3: [u8; 3],
    /// hrtz's accent (`states.json`), as `states.ts` shades it.
    accent: [u8; 3],
    /// `shadow16`'s two shadows, black at these opacities.
    near: f32,
    far: f32,
}

const LIGHT: Palette = Palette {
    surface: [0xFC, 0xFC, 0xFC],
    stroke: 0.0578,
    fg1: [0x24, 0x24, 0x24],
    fg2: [0x42, 0x42, 0x42],
    fg3: [0x61, 0x61, 0x61],
    accent: [102, 101, 156],
    near: 0.12,
    far: 0.14,
};

const DARK: Palette = Palette {
    surface: [0x2C, 0x2C, 0x2C],
    stroke: 0.2,
    fg1: [0xFF, 0xFF, 0xFF],
    fg2: [0xD6, 0xD6, 0xD6],
    fg3: [0xAD, 0xAD, 0xAD],
    accent: [0x8E, 0x8C, 0xD8],
    near: 0.24,
    far: 0.28,
};

/// The pop-up drawn, with where its box sits in the bitmap (the rest is its shadow).
pub struct Drawn {
    pub bitmap: Bitmap,
    pub box_x: i32,
    pub box_y: i32,
    pub box_w: i32,
    pub box_h: i32,
}

/// A run of text placed on the pop-up.
struct Run {
    text: String,
    px: i32,
    face: Face,
    color: [u8; 3],
    x: f32,
    baseline: i32,
}

fn icon_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Dpi => TOP_SPEED,
        Kind::Polling => PULSE,
        Kind::Profile => STACK,
    }
}

/// The pop-up at `scale` (the monitor's), in the light or dark theme, its text in Segoe UI
/// Variable Text through `fonts`.
pub fn render(m: &Message, dark: bool, scale: f32, fonts: &mut impl Fonts) -> Drawn {
    let s = scale * SIZE;
    let pal = if dark { DARK } else { LIGHT };
    let font = |v: f32| (v * s).round().max(1.0) as i32;
    let h = (HEIGHT * s).round() as i32;
    let (pad, gap, icon) = (PAD * s, GAP * s, ICON * s);
    let (vpx, dpx) = (font(VALUE_PX), font(DETAIL_PX));
    // Icon, value, then the dots or the detail, each centred on the row as a flex row centres.
    let icon_at = (pad, (h as f32 - icon) / 2.0);
    let mut x = pad + icon + gap;
    let mut runs = vec![Run {
        text: m.title.clone(),
        px: vpx,
        face: Face::Semibold,
        color: pal.fg1,
        x,
        baseline: centred(fonts, vpx, Face::Semibold, h as f32),
    }];
    x += fonts.width(&m.title, vpx, Face::Semibold) + gap;
    let mut dots = Vec::new();
    match m.of {
        Some((i, n)) if n > 1 => {
            let (r, step) = (DOT_R * s, DOT_STEP * s);
            for k in 0..n {
                let (color, alpha) = if k == i { (pal.accent, 1.0) } else { (pal.fg3, DOT_ALPHA) };
                dots.push((x + r + k as f32 * step, h as f32 / 2.0, r, color, alpha));
            }
            x += 2.0 * r + (n - 1) as f32 * step;
        }
        _ => {
            let baseline = centred(fonts, dpx, Face::Regular, h as f32);
            runs.push(Run { text: m.detail.clone(), px: dpx, face: Face::Regular, color: pal.fg3, x, baseline });
            x += fonts.width(&m.detail, dpx, Face::Regular);
        }
    }
    let w = (x + pad).ceil() as i32;
    // Room for the shadows: "0 0 2px" and "0 8px 16px" blur 1 and 8 px (CSS blurs by half the
    // radius) and reach three of that.
    let side = (24.0 * s).ceil() as i32;
    let (top, bottom) = ((16.0 * s).ceil() as i32 + 1, (32.0 * s).ceil() as i32);
    let (cw, ch) = (w + 2 * side, h + top + bottom);
    let mut c = Canvas::new(cw, ch);
    let r = RADIUS * s;
    let body = place(&rounded(w, h, r), w, h, cw, ch, side, top);
    // "0 0 0 1px" the hairline, then shadow16, under the surface.
    let edge = place(&rounded(w + 2, h + 2, r + 1.0), w + 2, h + 2, cw, ch, side - 1, top - 1);
    let far = blur(&shifted(&body, cw, (8.0 * s).round() as i32), cw, ch, 8.0 * s);
    let near = blur(&body, cw, ch, s);
    c.fill(0, 0, cw, &far, [0, 0, 0], pal.far);
    c.fill(0, 0, cw, &near, [0, 0, 0], pal.near);
    c.fill(0, 0, cw, &edge, [0, 0, 0], pal.stroke);
    c.fill(0, 0, cw, &body, pal.surface, 1.0);
    let k = icon / 20.0;
    let (ox, oy) = (side as f32 + icon_at.0, top as f32 + icon_at.1);
    let glyph: Vec<Vec<(f32, f32)>> = path::polygons(icon_of(m.kind))
        .into_iter()
        .map(|p| p.into_iter().map(|(u, v)| (ox + u * k, oy + v * k)).collect())
        .collect();
    c.fill(0, 0, cw, &path::fill(&glyph, cw, ch), pal.fg2, 1.0);
    for (x, y, r, color, alpha) in dots {
        let dot = path::fill(&[circle(side as f32 + x, top as f32 + y, r)], cw, ch);
        c.fill(0, 0, cw, &dot, color, alpha);
    }
    for run in &runs {
        let cov = fonts.coverage(&run.text, run.px, run.face, cw, ch, side as f32 + run.x, top + run.baseline);
        let ink: Vec<f32> = cov.iter().map(|v| (*v as f32 / 255.0).powf(1.0 / TEXT_GAMMA)).collect();
        c.fill(0, 0, cw, &ink, run.color, 1.0);
    }
    Drawn { bitmap: c.bitmap(), box_x: side, box_y: top, box_w: w, box_h: h }
}

/// The baseline of a run centred on a row `line` tall.
fn centred(fonts: &mut impl Fonts, px: i32, face: Face, line: f32) -> i32 {
    let (a, d) = fonts.metrics(px, face);
    ((line - (a + d) as f32) / 2.0).round() as i32 + a
}

/// A `w` x `h` mask put at (x, y) on a `cw` x `ch` one.
fn place(mask: &[f32], w: i32, h: i32, cw: i32, ch: i32, x: i32, y: i32) -> Vec<f32> {
    let mut out = vec![0.0; (cw * ch) as usize];
    for my in 0..h {
        let ty = y + my;
        if ty < 0 || ty >= ch {
            continue;
        }
        for mx in 0..w {
            let tx = x + mx;
            if tx >= 0 && tx < cw {
                out[(ty * cw + tx) as usize] = mask[(my * w + mx) as usize];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dpi() -> Message {
        Message { kind: Kind::Dpi, title: "1,600 DPI".into(), detail: "Stage 2".into(), of: Some((1, 4)) }
    }

    struct Fake;

    impl Fonts for Fake {
        fn width(&mut self, text: &str, px: i32, _: Face) -> f32 {
            text.chars().count() as f32 * px as f32 * 0.5
        }
        fn metrics(&mut self, px: i32, _: Face) -> (i32, i32) {
            (px * 3 / 4, px / 4)
        }
        fn coverage(&mut self, _: &str, _: i32, _: Face, w: i32, h: i32, _: f32, _: i32) -> Vec<u8> {
            vec![0; (w * h) as usize]
        }
    }

    /// At 125%, the pop-up's 80% comes to the page's own pixels.
    const PAGE: f32 = 1.25;

    #[test]
    fn a_dot_per_stage_or_the_detail() {
        let d = render(&dpi(), false, PAGE, &mut Fake);
        assert_eq!(d.box_h, 44);
        // Padding, icon, gap, "1,600 DPI" (9 × 7 in the fake font), gap, four dots, padding.
        assert_eq!(d.box_w, 16 + 20 + 12 + 63 + 12 + (6 + 3 * 12) + 16);
        assert_eq!((d.bitmap.width as i32, d.bitmap.height as i32), (d.box_w + 48, 44 + 17 + 32));
        // The surface is opaque where the box is, the shadow faint around it.
        let at = |x: i32, y: i32| d.bitmap.rgba[((y * d.bitmap.width as i32 + x) * 4 + 3) as usize];
        assert_eq!(at(d.box_x + d.box_w / 2, d.box_y + 2), 255);
        assert!(at(d.box_x + d.box_w / 2, d.box_y + d.box_h + 8) < 40);
        // The polling rate has no count: its detail shows, "Polling rate" at 12 px.
        let rate = Message { kind: Kind::Polling, title: "8K Hz".into(), detail: "Polling rate".into(), of: None };
        assert_eq!(render(&rate, false, PAGE, &mut Fake).box_w, 16 + 20 + 12 + 35 + 12 + 72 + 16);
        // One stage: no dots, the detail.
        let one = Message { of: Some((0, 1)), ..dpi() };
        assert_eq!(render(&one, false, PAGE, &mut Fake).box_w, 16 + 20 + 12 + 63 + 12 + 42 + 16);
        // At 100%, 80% of the page's 44 px; at 150%, half as big again as that.
        assert_eq!(render(&dpi(), true, 1.0, &mut Fake).box_h, 35);
        assert_eq!(render(&dpi(), true, 1.5, &mut Fake).box_h, 53);
    }

    /// Writes the pop-up for a DPI stage, the polling rate and a profile, in both themes at 100%
    /// and 150%, to `HRTZ_OUT` (or the temp folder): `cargo test --lib dump_osd -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "writes pictures"]
    fn dump_osd() {
        use crate::hud::text::Gdi;
        let dir = std::env::var("HRTZ_OUT").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let samples = [
            ("dpi", dpi()),
            (
                "polling",
                Message { kind: Kind::Polling, title: "8K Hz".into(), detail: "Polling rate".into(), of: None },
            ),
            (
                "profile",
                Message { kind: Kind::Profile, title: "Valorant".into(), detail: "Profile 2".into(), of: Some((1, 4)) },
            ),
        ];
        let mut fonts = Gdi::text().unwrap();
        for (name, m) in &samples {
            for dark in [false, true] {
                for scale in [1.0f32, 1.5] {
                    let b = render(m, dark, scale, &mut fonts).bitmap;
                    let png = crate::win::encode_png(b.width, b.height, &b.straight()).unwrap();
                    let theme = if dark { "dark" } else { "light" };
                    std::fs::write(dir.join(format!("osd-{name}-{theme}-{}.png", (scale * 100.0) as u32)), png)
                        .unwrap();
                }
            }
        }
        eprintln!("wrote to {}", dir.display());
    }
}

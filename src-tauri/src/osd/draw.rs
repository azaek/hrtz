//! The pop-up's look, drawn into a bitmap. The Flyout is the page's pop-up (`Osd.tsx`, before it
//! was native) as Edge drew it: a Windows 11 flyout in the theme's colours, 44 px tall with 8 px
//! corners, an icon, the value and a muted detail. The other styles are directions to compare in
//! the pop-up lab (`lab-osd.html`).

use serde::{Deserialize, Serialize};

use super::path;
use crate::hud::draw::{Bitmap, Canvas, Face, Fonts, Painter, TEXT_GAMMA, blur, circle, rounded, shifted};
use crate::hud::model::{Field, Tab};

/// Fluent's 20 px icons (`@fluentui/react-icons`), as the page showed them.
const TOP_SPEED: &str = "M10 2a8 8 0 0 1 5.44 13.87l-.08.06a.5.5 0 0 1-.6-.8l.25-.24a7 7 0 0 0 1.97-4.39h-1.5A.5.5 0 0 1 15 10c0-.27.2-.5.48-.5h1.5a7 7 0 0 0-6.48-6.48v1.5A.5.5 0 0 1 10 5c-.27 0-.5-.2-.5-.48v-1.5A7 7 0 0 0 5.42 4.7l1.06 1.06c.2.2.17.5-.02.7-.18.18-.5.2-.69.01L4.71 5.42A7 7 0 0 0 3.02 9.5h1.5c.27 0 .48.23.48.5s-.2.5-.48.5h-1.5c.12 1.7.85 3.24 1.97 4.39l.25.24.07.08a.5.5 0 0 1-.75.66A8 8 0 0 1 10 2m3.2 4.1a.5.5 0 0 1 .74.64l-.01.01-.02.04-.08.14a195 195 0 0 1-2.1 3.64l-.37.6q-.15.24-.3.39a1.5 1.5 0 0 1-2.12-2.12c.12-.12.46-.4.86-.72a153 153 0 0 1 3.23-2.5q.08-.05.12-.09l.04-.02";
const PULSE: &str = "M7 3a.5.5 0 0 1 .48.37l3.05 11.3 2.5-8.31a.5.5 0 0 1 .94-.04L15.35 10h2.15a.5.5 0 0 1 0 1H15a.5.5 0 0 1-.47-.32l-.98-2.62-2.57 8.58a.5.5 0 0 1-.96-.01L6.99 5.37l-1.5 5.27A.5.5 0 0 1 5 11H2.5a.5.5 0 0 1 0-1h2.12l1.9-6.64A.5.5 0 0 1 7 3";
const STACK: &str = "M2 5c0-1.1.9-2 2-2h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2zm2-1a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V5a1 1 0 0 0-1-1zm2 11a2 2 0 0 1-1.73-1H12a3 3 0 0 0 3-3V5.27c.6.34 1 .99 1 1.73v4a4 4 0 0 1-4 4zm2 2a2 2 0 0 1-1.73-1H12a5 5 0 0 0 5-5V7.27c.6.34 1 .99 1 1.73v2a6 6 0 0 1-6 6z";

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
    /// "1,600", "8K", or the profile's name.
    pub value: String,
    /// "DPI" or "Hz"; none for a profile.
    pub unit: Option<String>,
    /// "Stage 2", "Polling rate", "Profile 2".
    pub detail: String,
    /// Which of how many, from 0: the stage, or the profile, where there's more than one.
    pub of: Option<(u8, u8)>,
}

impl Message {
    /// The value with its unit: "1,600 DPI".
    pub fn title(&self) -> String {
        match &self.unit {
            Some(u) => format!("{} {u}", self.value),
            None => self.value.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// The page's pop-up: icon, value, detail.
    #[default]
    Flyout,
    /// The flyout with a dot per stage (or profile) in place of "Stage 2".
    Stages,
    /// Larger, on two lines: the value big, the detail under it.
    Large,
    /// A tab like the in-game HUD's, in its look.
    Hud,
}

/// How the pop-up looks and behaves; the lab tunes it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Design {
    pub style: Style,
    /// Percent of the normal size.
    pub size: u16,
    /// Corner radius, in pixels at 100%.
    pub radius: f32,
    /// From the bottom of the screen to the bottom of the pop-up, in pixels at 100%.
    pub bottom: f32,
    /// On screen this long before it fades.
    pub hold_ms: u32,
    /// A new value plays the entrance again, as the page's did; otherwise it changes in place.
    pub replay: bool,
}

impl Default for Design {
    fn default() -> Self {
        Self { style: Style::Flyout, size: 100, radius: 8.0, bottom: 136.0, hold_ms: 1200, replay: true }
    }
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

/// What's drawn on the surface besides text.
enum Mark {
    Icon { d: &'static str, x: f32, y: f32, size: f32, color: [u8; 3] },
    Dot { x: f32, y: f32, r: f32, color: [u8; 3], alpha: f32 },
}

fn icon_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Dpi => TOP_SPEED,
        Kind::Polling => PULSE,
        Kind::Profile => STACK,
    }
}

/// The pop-up at `scale` (the monitor's), in the light or dark theme. The HUD style is drawn by
/// the HUD's own painter, in the HUD's look; the others with `fonts`, in Segoe UI Variable Text.
pub fn render(
    m: &Message,
    design: &Design,
    dark: bool,
    scale: f32,
    fonts: &mut impl Fonts,
    hud: Option<(&mut Painter<impl Fonts>, crate::hud::draw::Look)>,
) -> Option<Drawn> {
    let s = scale * design.size as f32 / 100.0;
    if design.style == Style::Hud {
        let (painter, look) = hud?;
        return Some(hud_tab(m, s, painter, look));
    }
    let pal = if dark { DARK } else { LIGHT };
    let px = |v: f32| (v * s).round() as i32;
    let font = |v: f32| (v * s).round().max(1.0) as i32;
    let mut runs: Vec<Run> = Vec::new();
    let mut marks: Vec<Mark> = Vec::new();
    let (w, h);
    match design.style {
        Style::Flyout | Style::Stages => {
            h = px(44.0);
            let (pad, gap, icon) = (16.0 * s, 12.0 * s, 20.0 * s);
            let (vpx, dpx) = (font(14.0), font(12.0));
            let title = m.title();
            let mut x = pad;
            marks.push(Mark::Icon { d: icon_of(m.kind), x, y: (h as f32 - icon) / 2.0, size: icon, color: pal.fg2 });
            x += icon + gap;
            let vb = centred(fonts, vpx, Face::Semibold, 0.0, h as f32);
            x += fonts.width(&title, vpx, Face::Semibold) + gap;
            runs.push(Run {
                text: title,
                px: vpx,
                face: Face::Semibold,
                color: pal.fg1,
                x: pad + icon + gap,
                baseline: vb,
            });
            match (design.style, m.of) {
                (Style::Stages, Some((i, n))) if n > 1 => {
                    let (r, step) = (3.0 * s, 12.0 * s);
                    for k in 0..n {
                        let (color, alpha) = if k == i { (pal.accent, 1.0) } else { (pal.fg3, 0.35) };
                        marks.push(Mark::Dot { x: x + r + k as f32 * step, y: h as f32 / 2.0, r, color, alpha });
                    }
                    x += 2.0 * r + (n - 1) as f32 * step;
                }
                _ => {
                    let db = centred(fonts, dpx, Face::Regular, 0.0, h as f32);
                    runs.push(Run {
                        text: m.detail.clone(),
                        px: dpx,
                        face: Face::Regular,
                        color: pal.fg3,
                        x,
                        baseline: db,
                    });
                    x += fonts.width(&m.detail, dpx, Face::Regular);
                }
            }
            w = (x + pad).ceil() as i32;
        }
        Style::Large => {
            h = px(64.0);
            let (pad, gap, icon) = (20.0 * s, 14.0 * s, 24.0 * s);
            let (vpx, upx, dpx) = (font(20.0), font(14.0), font(12.0));
            let mut x = pad;
            marks.push(Mark::Icon { d: icon_of(m.kind), x, y: (h as f32 - icon) / 2.0, size: icon, color: pal.fg2 });
            x += icon + gap;
            // Subtitle 1 (20/28) over Caption 1 (12/16), centred together.
            let top = (h as f32 - 44.0 * s) / 2.0;
            let vb = centred(fonts, vpx, Face::Semibold, top, 28.0 * s);
            let db = centred(fonts, dpx, Face::Regular, top + 28.0 * s, 16.0 * s);
            runs.push(Run { text: m.value.clone(), px: vpx, face: Face::Semibold, color: pal.fg1, x, baseline: vb });
            let mut line = fonts.width(&m.value, vpx, Face::Semibold);
            if let Some(u) = &m.unit {
                let ux = x + line + 4.0 * s;
                runs.push(Run { text: u.clone(), px: upx, face: Face::Regular, color: pal.fg2, x: ux, baseline: vb });
                line += 4.0 * s + fonts.width(u, upx, Face::Regular);
            }
            runs.push(Run { text: m.detail.clone(), px: dpx, face: Face::Regular, color: pal.fg3, x, baseline: db });
            line = line.max(fonts.width(&m.detail, dpx, Face::Regular));
            w = (x + line + pad).ceil() as i32;
        }
        Style::Hud => unreachable!(),
    }
    // Room for the shadows: "0 0 2px" and "0 8px 16px" blur 1 and 8 px (CSS blurs by half the
    // radius) and reach three of that.
    let side = (24.0 * s).ceil() as i32;
    let (top, bottom) = ((16.0 * s).ceil() as i32 + 1, (32.0 * s).ceil() as i32);
    let (cw, ch) = (w + 2 * side, h + top + bottom);
    let mut c = Canvas::new(cw, ch);
    let r = design.radius * s;
    let body = place(&rounded(w, h, r), w, h, cw, ch, side, top);
    // "0 0 0 1px" the hairline, then shadow16, under the surface.
    let edge = place(&rounded(w + 2, h + 2, r + 1.0), w + 2, h + 2, cw, ch, side - 1, top - 1);
    let far = blur(&shifted(&body, cw, (8.0 * s).round() as i32), cw, ch, 8.0 * s);
    let near = blur(&body, cw, ch, s);
    c.fill(0, 0, cw, &far, [0, 0, 0], pal.far);
    c.fill(0, 0, cw, &near, [0, 0, 0], pal.near);
    c.fill(0, 0, cw, &edge, [0, 0, 0], pal.stroke);
    c.fill(0, 0, cw, &body, pal.surface, 1.0);
    for mark in &marks {
        match *mark {
            Mark::Icon { d, x, y, size, color } => {
                let k = size / 20.0;
                let (ox, oy) = (side as f32 + x, top as f32 + y);
                let polys: Vec<Vec<(f32, f32)>> = path::polygons(d)
                    .into_iter()
                    .map(|p| p.into_iter().map(|(u, v)| (ox + u * k, oy + v * k)).collect())
                    .collect();
                c.fill(0, 0, cw, &path::fill(&polys, cw, ch), color, 1.0);
            }
            Mark::Dot { x, y, r, color, alpha } => {
                let dot = path::fill(&[circle(side as f32 + x, top as f32 + y, r)], cw, ch);
                c.fill(0, 0, cw, &dot, color, alpha);
            }
        }
    }
    for run in &runs {
        let cov = fonts.coverage(&run.text, run.px, run.face, cw, ch, side as f32 + run.x, top + run.baseline);
        let ink: Vec<f32> = cov.iter().map(|v| (*v as f32 / 255.0).powf(1.0 / TEXT_GAMMA)).collect();
        c.fill(0, 0, cw, &ink, run.color, 1.0);
    }
    Some(Drawn { bitmap: c.bitmap(), box_x: side, box_y: top, box_w: w, box_h: h })
}

/// The baseline of a run centred on a line `line` tall from `top`, as a flex row centres its
/// items.
fn centred(fonts: &mut impl Fonts, px: i32, face: Face, top: f32, line: f32) -> i32 {
    let (a, d) = fonts.metrics(px, face);
    (top + (line - (a + d) as f32) / 2.0).round() as i32 + a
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

/// The HUD style: the value as the HUD's own tab, in the HUD's look and size.
fn hud_tab(m: &Message, scale: f32, painter: &mut Painter<impl Fonts>, look: crate::hud::draw::Look) -> Drawn {
    let (field, label) = match m.kind {
        Kind::Dpi => (Field::Dpi, "DPI"),
        Kind::Polling => (Field::Polling, "Polling"),
        Kind::Profile => (Field::Profile, "Profile"),
    };
    let tab = Tab {
        field,
        label,
        value: m.value.clone()
            + &m.unit.as_ref().filter(|_| m.kind == Kind::Polling).map(|u| format!(" {u}")).unwrap_or_default(),
        note: m.of.filter(|(_, n)| *n > 1 && m.kind == Kind::Dpi).map(|(i, n)| format!("{}/{n}", i + 1)),
        ..Tab::default()
    };
    painter.set(std::slice::from_ref(&tab), scale, look);
    let bitmap = painter.compose(&[1.0], &[0.0]).unwrap_or(Bitmap { width: 0, height: 0, rgba: Vec::new() });
    let (bleed, w, h) = painter.layout.as_ref().map_or((0, 0, 0), |l| (l.bleed, l.inner_w, l.inner_h));
    Drawn { bitmap, box_x: bleed, box_y: bleed, box_w: w, box_h: h }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dpi() -> Message {
        Message {
            kind: Kind::Dpi,
            value: "1,600".into(),
            unit: Some("DPI".into()),
            detail: "Stage 2".into(),
            of: Some((1, 4)),
        }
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

    #[test]
    fn the_flyout_is_the_pages_size() {
        let d = render(&dpi(), &Design::default(), false, 1.0, &mut Fake, None::<(&mut Painter<Fake>, _)>).unwrap();
        assert_eq!(d.box_h, 44);
        // Padding, icon, gaps and the two runs: 16 + 20 + 12 + 9 * 7 + 12 + 7 * 6 + 16.
        assert_eq!(d.box_w, 181);
        assert_eq!((d.bitmap.width as i32, d.bitmap.height as i32), (181 + 48, 44 + 17 + 32));
        // The surface is opaque where the box is, the shadow faint around it.
        let at = |x: i32, y: i32| d.bitmap.rgba[((y * d.bitmap.width as i32 + x) * 4 + 3) as usize];
        assert_eq!(at(d.box_x + d.box_w / 2, d.box_y + 2), 255);
        assert!(at(d.box_x + d.box_w / 2, d.box_y + d.box_h + 8) < 40);
        // At 150% everything's half as big again.
        let big = render(&dpi(), &Design::default(), false, 1.5, &mut Fake, None::<(&mut Painter<Fake>, _)>).unwrap();
        assert_eq!(big.box_h, 66);
    }

    #[test]
    fn stages_draw_a_dot_each_and_large_is_taller() {
        let stages = Design { style: Style::Stages, ..Design::default() };
        let flyout = render(&dpi(), &Design::default(), true, 1.0, &mut Fake, None::<(&mut Painter<Fake>, _)>).unwrap();
        let dots = render(&dpi(), &stages, true, 1.0, &mut Fake, None::<(&mut Painter<Fake>, _)>).unwrap();
        // Four dots, 6 px across and 12 px apart, in place of "Stage 2" (42 px in the fake font).
        assert_eq!(dots.box_w, flyout.box_w - 42 + (6 + 3 * 12));
        let large = Design { style: Style::Large, ..Design::default() };
        let l = render(&dpi(), &large, true, 1.0, &mut Fake, None::<(&mut Painter<Fake>, _)>).unwrap();
        assert_eq!(l.box_h, 64);
    }

    /// Writes the pop-up in each style, both themes and two scales, to `HRTZ_OUT` (or the temp
    /// folder): `cargo test --lib dump_osd -- --ignored`.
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
                Message {
                    kind: Kind::Polling,
                    value: "8K".into(),
                    unit: Some("Hz".into()),
                    detail: "Polling rate".into(),
                    of: None,
                },
            ),
            (
                "profile",
                Message {
                    kind: Kind::Profile,
                    value: "Valorant".into(),
                    unit: None,
                    detail: "Profile 2".into(),
                    of: Some((1, 4)),
                },
            ),
        ];
        let mut fonts = Gdi::text().unwrap();
        let mut hud = Painter::new(Gdi::new().unwrap());
        let look = crate::hud::draw::Look::of(&crate::store::Prefs::default().hud);
        for style in [Style::Flyout, Style::Stages, Style::Large, Style::Hud] {
            for (name, m) in &samples {
                for dark in [false, true] {
                    for scale in [1.0f32, 1.5] {
                        let design = Design { style, ..Design::default() };
                        let d = render(m, &design, dark, scale, &mut fonts, Some((&mut hud, look))).unwrap();
                        let b = &d.bitmap;
                        let png = crate::win::encode_png(b.width, b.height, &b.straight()).unwrap();
                        let theme = if dark { "dark" } else { "light" };
                        let file =
                            format!("osd-{style:?}-{name}-{theme}-{}.png", (scale * 100.0) as u32).to_lowercase();
                        std::fs::write(dir.join(file), png).unwrap();
                    }
                }
            }
        }
        eprintln!("wrote to {}", dir.display());
    }
}

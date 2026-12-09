//! SVG path data as polygons, for the pop-up's icons. Fluent's icons use absolute and relative
//! M, L, H, V, C, S, Q, T, A and Z, with numbers run together as SVG allows ("1.1.9-2" is 1.1,
//! .9 and -2) and arc flags written as single digits.

/// Points per curve, and per quarter turn of an arc: plenty at 20 to 30 px.
const STEPS: usize = 10;

/// The closed outlines of `d`, its curves cut into short lines.
pub fn polygons(d: &str) -> Vec<Vec<(f32, f32)>> {
    let mut c = Cursor { s: d.as_bytes(), i: 0 };
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut poly: Vec<(f32, f32)> = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    // The last curve's second control point, for S and T.
    let mut last_c: Option<(f32, f32)> = None;
    let mut last_q: Option<(f32, f32)> = None;
    let close = |poly: &mut Vec<(f32, f32)>, out: &mut Vec<Vec<(f32, f32)>>| {
        if poly.len() > 2 {
            out.push(std::mem::take(poly));
        }
        poly.clear();
    };
    while let Some(cmd) = c.command() {
        let rel = cmd.is_ascii_lowercase();
        let up = cmd.to_ascii_uppercase();
        let mut first = true;
        loop {
            if !first && (up == b'Z' || !c.more()) {
                break;
            }
            first = false;
            let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
            let (mut c2, mut q1) = (None, None);
            match up {
                b'M' => {
                    let (Some(nx), Some(ny)) = (c.num(), c.num()) else { return out };
                    close(&mut poly, &mut out);
                    (x, y) = (ox + nx, oy + ny);
                    (sx, sy) = (x, y);
                    poly.push((x, y));
                    // Further pairs are lines.
                    while c.more() {
                        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
                        let (Some(nx), Some(ny)) = (c.num(), c.num()) else { return out };
                        (x, y) = (ox + nx, oy + ny);
                        poly.push((x, y));
                    }
                }
                b'L' => {
                    let (Some(nx), Some(ny)) = (c.num(), c.num()) else { return out };
                    (x, y) = (ox + nx, oy + ny);
                    poly.push((x, y));
                }
                b'H' => {
                    let Some(nx) = c.num() else { return out };
                    x = ox + nx;
                    poly.push((x, y));
                }
                b'V' => {
                    let Some(ny) = c.num() else { return out };
                    y = oy + ny;
                    poly.push((x, y));
                }
                b'C' | b'S' => {
                    let p1 = if up == b'C' {
                        let (Some(a), Some(b)) = (c.num(), c.num()) else { return out };
                        (ox + a, oy + b)
                    } else {
                        last_c.map_or((x, y), |(lx, ly)| (2.0 * x - lx, 2.0 * y - ly))
                    };
                    let (Some(a), Some(b), Some(ex), Some(ey)) = (c.num(), c.num(), c.num(), c.num()) else {
                        return out;
                    };
                    let p2 = (ox + a, oy + b);
                    let end = (ox + ex, oy + ey);
                    cubic(&mut poly, (x, y), p1, p2, end);
                    (x, y) = end;
                    c2 = Some(p2);
                }
                b'Q' | b'T' => {
                    let p1 = if up == b'Q' {
                        let (Some(a), Some(b)) = (c.num(), c.num()) else { return out };
                        (ox + a, oy + b)
                    } else {
                        last_q.map_or((x, y), |(lx, ly)| (2.0 * x - lx, 2.0 * y - ly))
                    };
                    let (Some(ex), Some(ey)) = (c.num(), c.num()) else { return out };
                    let end = (ox + ex, oy + ey);
                    // A quadratic is the cubic with its controls two thirds of the way along.
                    let k = 2.0 / 3.0;
                    let a = (x + k * (p1.0 - x), y + k * (p1.1 - y));
                    let b = (end.0 + k * (p1.0 - end.0), end.1 + k * (p1.1 - end.1));
                    cubic(&mut poly, (x, y), a, b, end);
                    (x, y) = end;
                    q1 = Some(p1);
                }
                b'A' => {
                    let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(ex), Some(ey)) =
                        (c.num(), c.num(), c.num(), c.flag(), c.flag(), c.num(), c.num())
                    else {
                        return out;
                    };
                    let end = (ox + ex, oy + ey);
                    arc(&mut poly, (x, y), rx, ry, rot, large, sweep, end);
                    (x, y) = end;
                }
                b'Z' => {
                    close(&mut poly, &mut out);
                    (x, y) = (sx, sy);
                    poly.push((x, y));
                }
                _ => return out,
            }
            last_c = c2;
            last_q = q1;
        }
    }
    close(&mut poly, &mut out);
    out
}

struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',') {
            self.i += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let b = *self.s.get(self.i)?;
        if b.is_ascii_alphabetic() && b != b'e' && b != b'E' {
            self.i += 1;
            Some(b)
        } else {
            None
        }
    }

    /// Whether another number follows before the next command.
    fn more(&mut self) -> bool {
        self.skip();
        self.s.get(self.i).is_some_and(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.'))
    }

    fn num(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        let s = self.s;
        let mut i = self.i;
        if i < s.len() && matches!(s[i], b'-' | b'+') {
            i += 1;
        }
        let mut dot = false;
        while i < s.len() && (s[i].is_ascii_digit() || (s[i] == b'.' && !dot)) {
            dot |= s[i] == b'.';
            i += 1;
        }
        if i < s.len() && matches!(s[i], b'e' | b'E') {
            let mut j = i + 1;
            if j < s.len() && matches!(s[j], b'-' | b'+') {
                j += 1;
            }
            if j < s.len() && s[j].is_ascii_digit() {
                i = j;
                while i < s.len() && s[i].is_ascii_digit() {
                    i += 1;
                }
            }
        }
        self.i = i;
        std::str::from_utf8(&s[start..i]).ok()?.parse().ok()
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let b = *self.s.get(self.i)?;
        self.i += 1;
        match b {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

fn cubic(poly: &mut Vec<(f32, f32)>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)) {
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        poly.push((a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1));
    }
}

/// An elliptical arc, by the SVG spec's conversion from its end points to its centre (F.6.5).
#[allow(clippy::too_many_arguments)]
fn arc(
    poly: &mut Vec<(f32, f32)>,
    from: (f32, f32),
    rx: f32,
    ry: f32,
    rotation: f32,
    large: bool,
    sweep: bool,
    to: (f32, f32),
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        poly.push(to);
        return;
    }
    let phi = rotation.to_radians();
    let (sin, cos) = phi.sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    // Radii too small to reach are scaled up until they just do.
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let k = lambda.sqrt();
        rx *= k;
        ry *= k;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = (num / den).max(0.0).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cx1, cy1) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let (cx, cy) = (cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0, sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0);
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_nan() { 0.0 } else { a }
    };
    let start = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut delta = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let tau = std::f32::consts::TAU;
    if !sweep && delta > 0.0 {
        delta -= tau;
    } else if sweep && delta < 0.0 {
        delta += tau;
    }
    let n = ((delta.abs() / (tau / 4.0)) * STEPS as f32).ceil().max(1.0) as usize;
    for i in 1..=n {
        let t = start + delta * i as f32 / n as f32;
        let (s, c) = t.sin_cos();
        let (ex, ey) = (rx * c, ry * s);
        poly.push((cos * ex - sin * ey + cx, sin * ex + cos * ey + cy));
    }
    // End exactly where the path says.
    if let Some(last) = poly.last_mut() {
        *last = to;
    }
}

/// The coverage of closed outlines by the non-zero rule, as SVG fills them, `w` x `h`: 16 rows of
/// samples per pixel, each adding the exact share of every pixel its spans cross.
pub fn fill(polys: &[Vec<(f32, f32)>], w: i32, h: i32) -> Vec<f32> {
    const ROWS: usize = 16;
    let mut out = vec![0.0f32; (w.max(0) * h.max(0)) as usize];
    let mut xs: Vec<(f32, i32)> = Vec::new();
    for py in 0..h.max(0) {
        let row = &mut out[(py * w) as usize..((py + 1) * w) as usize];
        for sub in 0..ROWS {
            let y = py as f32 + (sub as f32 + 0.5) / ROWS as f32;
            xs.clear();
            for poly in polys {
                for (i, a) in poly.iter().enumerate() {
                    let b = poly[(i + 1) % poly.len()];
                    if (a.1 <= y) != (b.1 <= y) {
                        let dir = if b.1 > a.1 { 1 } else { -1 };
                        xs.push((a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0), dir));
                    }
                }
            }
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for pair in xs.windows(2) {
                winding += pair[0].1;
                if winding == 0 {
                    continue;
                }
                let (x0, x1) = (pair[0].0.max(0.0), pair[1].0.min(w as f32));
                let mut px = x0.floor() as i32;
                while x1 > x0 && (px as f32) < x1 {
                    row[px as usize] += (x1.min(px as f32 + 1.0) - x0.max(px as f32)) / ROWS as f32;
                    px += 1;
                }
            }
        }
    }
    for v in &mut out {
        *v = v.min(1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The area inside, in square units.
    fn area(polys: &[Vec<(f32, f32)>], size: i32) -> f32 {
        fill(polys, size, size).iter().sum()
    }

    #[test]
    fn reads_run_together_numbers() {
        let mut c = Cursor { s: b"1.1.9-2.5e1 .5", i: 0 };
        assert_eq!([c.num(), c.num(), c.num(), c.num()], [Some(1.1), Some(0.9), Some(-25.0), Some(0.5)]);
    }

    #[test]
    fn squares_lines_and_holes() {
        assert!((area(&polygons("M2 2h10v10H2z"), 20) - 100.0).abs() < 0.5);
        // A hole drawn the other way round is left empty by the non-zero rule.
        let ring = polygons("M2 2h10v10H2zM4 4v6h6V4z");
        assert!((area(&ring, 20) - 64.0).abs() < 0.5);
        // The same way round, it's filled.
        let filled = polygons("M2 2h10v10H2zM4 4h6v6H4z");
        assert!((area(&filled, 20) - 100.0).abs() < 0.5);
    }

    #[test]
    fn arcs_make_circles() {
        // Two half circles of radius 5: 78.5 square units.
        let disc = polygons("M5 10a5 5 0 1 1 10 0a5 5 0 1 1-10 0z");
        assert!((area(&disc, 20) - 78.54).abs() < 0.8, "{}", area(&disc, 20));
        // Arc flags run together with the numbers after them.
        let same = polygons("M5 10a5 5 0 1110 0a5 5 0 11-10 0z");
        assert!((area(&same, 20) - 78.54).abs() < 0.8);
    }

    #[test]
    fn curves_meet_their_ends() {
        let p = polygons("M0 0c0 5 5 10 10 10s10-5 10-10q-5-5-10 0t-10 0z");
        let pts: Vec<_> = p.iter().flatten().collect();
        assert!(pts.iter().any(|&&(x, y)| (x - 10.0).abs() < 1e-4 && (y - 10.0).abs() < 1e-4));
        assert!(pts.iter().any(|&&(x, y)| (x - 20.0).abs() < 1e-4 && y.abs() < 1e-4));
    }
}

//! DeepSlope core: turn a list of numbers into a polyline.
//!
//! Rules (agreed spec):
//! - Segment 0 starts at the origin and runs along +x with length `n0`.
//! - Segment `i >= 1` has length `ni` and turns by `atan(ni / n(i-1))`
//!   relative to the previous segment's direction. The previous number is the
//!   "run" and the current one is the "rise", so every turn is strictly within
//!   ±90°. A negative ratio turns clockwise.
//! - Zero is not allowed (it would make a zero run or a zero-length segment).
//! - A negative number has a negative length: its segment is drawn backwards
//!   (rotated 180°) from the heading. The heading the next turn builds on is
//!   not flipped. See `segment_length` and `turn` to change either rule.
//!
//! This crate has no dependencies, so it compiles unchanged for native and
//! `wasm32-unknown-unknown`.

pub mod ec;
pub mod oeis;

use std::fmt;
use std::str::FromStr;

/// A point on the plane. `y` grows upward (maths convention).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The list was empty.
    Empty,
    /// The number at this index was zero.
    Zero(usize),
    /// The number at this index was NaN or infinite.
    NotFinite(usize),
    /// A token could not be parsed as a number.
    Parse { index: usize, token: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Empty => write!(f, "the list of numbers is empty"),
            Error::Zero(i) => write!(f, "number #{i} is zero; zeros are not allowed"),
            Error::NotFinite(i) => write!(f, "number #{i} is not a finite number"),
            Error::Parse { index, token } => {
                write!(f, "number #{index} ({token:?}) is not a number")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Parse numbers separated by whitespace and/or commas, e.g. `"3, 4 -2\n5"`.
pub fn parse_numbers(text: &str) -> Result<Vec<f64>, Error> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .enumerate()
        .map(|(index, token)| {
            f64::from_str(token).map_err(|_| Error::Parse {
                index,
                token: token.to_string(),
            })
        })
        .collect()
}

/// The direction (radians, counter-clockwise from +x) of every segment.
pub fn headings(numbers: &[f64]) -> Result<Vec<f64>, Error> {
    validate(numbers)?;
    let mut out = Vec::with_capacity(numbers.len());
    let mut heading = 0.0_f64;
    out.push(heading);
    for pair in numbers.windows(2) {
        heading += turn(pair[0], pair[1]);
        out.push(heading);
    }
    Ok(out)
}

/// How far segment `i` turns from segment `i - 1`, in radians.
///
/// BEHAVIOUR KNOB (negative slope): the plain slope `atan(rise / run)`, so the
/// sign of the ratio picks the direction and turns stay within ±90°.
/// For "negative run points backward" (turns up to ±180°) use
/// `rise.atan2(run)` instead.
pub fn turn(run: f64, rise: f64) -> f64 {
    (rise / run).atan()
}

/// The signed length a number is drawn with along its heading.
///
/// BEHAVIOUR KNOB (negative length): a negative number gives a negative
/// length, so its segment is drawn backwards (turned around 180°).
/// To draw every segment forwards instead, return `n.abs()`.
///
/// Note: only the drawn segment is reversed. The heading in `headings` keeps
/// its unflipped value, so the next turn is measured from it. To make the
/// flip carry forward, add `PI` to `heading` in `headings` when `n < 0`.
pub fn segment_length(n: f64) -> f64 {
    n
}

/// The polyline's vertices: the origin, then the end of each segment.
/// For `k` numbers this returns `k + 1` points.
pub fn points(numbers: &[f64]) -> Result<Vec<Point>, Error> {
    let headings = headings(numbers)?;
    let mut p = Point { x: 0.0, y: 0.0 };
    let mut out = Vec::with_capacity(numbers.len() + 1);
    out.push(p);
    for (&n, &h) in numbers.iter().zip(&headings) {
        let len = segment_length(n);
        p = Point {
            x: p.x + len * h.cos(),
            y: p.y + len * h.sin(),
        };
        out.push(p);
    }
    Ok(out)
}

/// The first `count` Fibonacci numbers, starting `1, 1, 2, 3, ...`
/// (the leading 0 is left out because zeros are not allowed).
/// `f64` holds them exactly up to about term 78 and approximately up to term
/// 1476, after which they overflow to infinity.
pub fn fibonacci(count: usize) -> Vec<f64> {
    let (mut a, mut b) = (1.0_f64, 1.0_f64);
    (0..count)
        .map(|_| {
            let out = a;
            (a, b) = (b, a + b);
            out
        })
        .collect()
}

/// How world coordinates are squeezed before fitting to the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scale {
    /// True proportions. Sequences that grow fast shrink the early part to a dot.
    #[default]
    Linear,
    /// Keep each point's angle around the origin but replace its distance `r`
    /// with `ln(1 + r)`. Small and huge parts are both visible. Only the
    /// corners are moved, so segments stay straight, but their lengths and
    /// the angles between them are no longer true.
    LogRadial,
}

impl Scale {
    pub fn apply(self, points: &[Point]) -> Vec<Point> {
        match self {
            Scale::Linear => points.to_vec(),
            Scale::LogRadial => points
                .iter()
                .map(|p| {
                    let r = p.x.hypot(p.y);
                    if r == 0.0 {
                        return *p;
                    }
                    let k = r.ln_1p() / r;
                    Point { x: p.x * k, y: p.y * k }
                })
                .collect(),
        }
    }
}

/// Axis-aligned bounding box `(min, max)` of some points.
pub fn bounds(points: &[Point]) -> Option<(Point, Point)> {
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(lo, hi), p| {
        (
            Point { x: lo.x.min(p.x), y: lo.y.min(p.y) },
            Point { x: hi.x.max(p.x), y: hi.y.max(p.y) },
        )
    }))
}

/// Drawing options shared by the SVG output and the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    /// Colour each segment (and triangle) along a start-to-end gradient.
    pub color: bool,
    /// Fill the triangle formed by each pair of neighbouring segments.
    pub fill: bool,
}

/// How opaque filled triangles are (0 to 1). They overlap a lot, so they are
/// see-through and the lines are drawn on top.
pub const FILL_OPACITY: f64 = 0.3;
/// Line colour when `Style::color` is off.
pub const PLAIN_LINE: [u8; 3] = [0x1f, 0x6f, 0xeb];
/// Start marker colour (black, so it never clashes with the gradient).
pub const START_MARK: [u8; 3] = [0x22, 0x22, 0x22];

/// The triangles for `Style::fill`: for each step, the start of segment `n`,
/// the shared corner, and the end of segment `n + 1`. That is three
/// consecutive vertices. For `k` points there are `k - 2` triangles.
pub fn triangles(points: &[Point]) -> impl Iterator<Item = [Point; 3]> + '_ {
    points.windows(3).map(|w| [w[0], w[1], w[2]])
}

/// The colour for an item at `index` of `total`: the first is always the
/// gradient's start colour and the last its end colour, however many there are.
pub fn color_at(index: usize, total: usize) -> [u8; 3] {
    gradient(if total > 1 { index as f64 / (total - 1) as f64 } else { 0.0 })
}

/// The start-to-end colour gradient, for `t` from 0 (first) to 1 (last).
///
/// It sweeps 240° around the colour wheel, from blue (hue 265°) back through
/// cyan, green and yellow to red (hue 25°), while lightness rises a little. It
/// works in OKLCH, a colour space where equal steps look equally different, so
/// the change is even along the way and the two ends are as far apart as a
/// sweep can make them. Not going the full 360° keeps the ends from meeting.
pub fn gradient(t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let hue = (265.0 - 240.0 * t).to_radians();
    let lightness = 0.52 + 0.18 * t;
    let chroma = 0.16;
    oklab_to_srgb(lightness, chroma * hue.cos(), chroma * hue.sin())
}

/// OKLab → 8-bit sRGB (out-of-gamut colours are clipped).
fn oklab_to_srgb(l: f64, a: f64, b: f64) -> [u8; 3] {
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    let linear = [
        4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_,
        -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701 * s_,
    ];
    linear.map(|c| {
        let c = c.clamp(0.0, 1.0);
        let srgb = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (srgb * 255.0).round() as u8
    })
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Render the polyline as a standalone SVG, scaled to fit `width` x `height`.
pub fn to_svg(points: &[Point], width: f64, height: f64) -> String {
    to_svg_styled(points, width, height, None, Style::default())
}

/// Like `to_svg`, with an optional caption along the top (e.g. the sequence's
/// description) and drawing options. The drawing moves down to make room for
/// the caption.
pub fn to_svg_styled(
    points: &[Point],
    width: f64,
    height: f64,
    caption: Option<&str>,
    style: Style,
) -> String {
    let top = if caption.is_some() { 28.0 } else { 0.0 };
    let fit = Fit::new(points, width, height - top, 20.0);
    let screen = |p: Point| {
        let (x, y) = fit.apply(p);
        (x, y + top)
    };
    let mut body = String::new();
    if let Some(c) = caption {
        // SVG text doesn't wrap: shorten to roughly what fits (~7px a character).
        let max = ((width - 24.0) / 7.0).max(10.0) as usize;
        let c = if c.chars().count() > max {
            format!("{}…", c.chars().take(max - 1).collect::<String>())
        } else {
            c.to_string()
        };
        body += &format!(
            "<text x=\"12\" y=\"20\" font-family=\"sans-serif\" font-size=\"14\" \
fill=\"#333\">{}</text>\n",
            xml_escape(&c)
        );
    }
    if style.fill {
        let total = points.len().saturating_sub(2);
        body += &format!("<g fill-opacity=\"{FILL_OPACITY}\" stroke=\"none\">\n");
        for (i, tri) in triangles(points).enumerate() {
            let color = if style.color { color_at(i, total) } else { PLAIN_LINE };
            let [a, b, c] = tri.map(screen);
            body += &format!(
                "<polygon points=\"{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}\" fill=\"{}\"/>\n",
                a.0, a.1, b.0, b.1, c.0, c.1,
                hex(color)
            );
        }
        body += "</g>\n";
    }
    if style.color {
        // One <line> per segment, each with its own colour.
        let total = points.len().saturating_sub(1);
        body += "<g stroke-width=\"2\" stroke-linecap=\"round\">\n";
        for (i, w) in points.windows(2).enumerate() {
            let (a, b) = (screen(w[0]), screen(w[1]));
            body += &format!(
                "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{}\"/>\n",
                a.0, a.1, b.0, b.1,
                hex(color_at(i, total))
            );
        }
        body += "</g>\n";
    } else {
        let path: Vec<String> = points
            .iter()
            .map(|&p| {
                let (x, y) = screen(p);
                format!("{x:.2},{y:.2}")
            })
            .collect();
        body += &format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" \
stroke-linejoin=\"round\" stroke-linecap=\"round\"/>\n",
            path.join(" "),
            hex(PLAIN_LINE)
        );
    }
    let (ox, oy) = screen(points.first().copied().unwrap_or(Point { x: 0.0, y: 0.0 }));
    body += &format!(
        "<circle cx=\"{ox:.2}\" cy=\"{oy:.2}\" r=\"4\" fill=\"{}\"/>\n",
        hex(START_MARK)
    );
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
viewBox=\"0 0 {width} {height}\">\n\
<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n\
{body}</svg>\n"
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Maps world coordinates into a `width` x `height` screen box (y down),
/// keeping the aspect ratio and leaving `margin` on every side.
#[derive(Debug, Clone, Copy)]
pub struct Fit {
    scale: f64,
    offset_x: f64,
    offset_y: f64,
    height: f64,
}

impl Fit {
    pub fn new(points: &[Point], width: f64, height: f64, margin: f64) -> Self {
        let (lo, hi) = bounds(points).unwrap_or((Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 0.0 }));
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        let avail_w = (width - 2.0 * margin).max(1.0);
        let avail_h = (height - 2.0 * margin).max(1.0);
        let scale = match (w > 0.0, h > 0.0) {
            (true, true) => (avail_w / w).min(avail_h / h),
            (true, false) => avail_w / w,
            (false, true) => avail_h / h,
            (false, false) => 1.0,
        };
        // Centre the drawing in the box.
        let offset_x = margin + (avail_w - w * scale) / 2.0 - lo.x * scale;
        let offset_y = margin + (avail_h - h * scale) / 2.0 - lo.y * scale;
        Fit { scale, offset_x, offset_y, height }
    }

    /// World point → screen point (y flipped so up is up).
    pub fn apply(&self, p: Point) -> (f64, f64) {
        (
            self.offset_x + p.x * self.scale,
            self.height - (self.offset_y + p.y * self.scale),
        )
    }
}

fn validate(numbers: &[f64]) -> Result<(), Error> {
    if numbers.is_empty() {
        return Err(Error::Empty);
    }
    for (i, &n) in numbers.iter().enumerate() {
        if !n.is_finite() {
            return Err(Error::NotFinite(i));
        }
        if n == 0.0 {
            return Err(Error::Zero(i));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_4;

    fn close(a: Point, x: f64, y: f64) {
        assert!((a.x - x).abs() < 1e-9 && (a.y - y).abs() < 1e-9, "{a:?} != ({x}, {y})");
    }

    #[test]
    fn first_segment_runs_along_x() {
        let p = points(&[5.0]).unwrap();
        close(p[0], 0.0, 0.0);
        close(p[1], 5.0, 0.0);
    }

    #[test]
    fn equal_numbers_turn_45_degrees_each_time() {
        // 1,1,1: headings 0°, 45°, 90°.
        let h = headings(&[1.0, 1.0, 1.0]).unwrap();
        assert!((h[1] - FRAC_PI_4).abs() < 1e-12);
        assert!((h[2] - 2.0 * FRAC_PI_4).abs() < 1e-12);
        let p = points(&[1.0, 1.0, 1.0]).unwrap();
        let s = 0.5_f64.sqrt();
        close(p[2], 1.0 + s, s);
        close(p[3], 1.0 + s, s + 1.0);
    }

    #[test]
    fn three_four_is_a_3_4_5_turn() {
        // run 3, rise 4: segment 1 points along (3,4)/5 with length 4.
        let p = points(&[3.0, 4.0]).unwrap();
        close(p[2], 3.0 + 4.0 * 0.6, 4.0 * 0.8);
    }

    #[test]
    fn negative_ratio_turns_clockwise_and_negative_length_goes_backwards() {
        // 3 then -4: turn atan(-4/3) ≈ -53°, then drawn backwards with length 4.
        let p = points(&[3.0, -4.0]).unwrap();
        close(p[2], 3.0 - 4.0 * 0.6, 4.0 * 0.8);
        // A negative first number runs along -x.
        close(points(&[-5.0]).unwrap()[1], -5.0, 0.0);
        // Two negatives give a positive ratio: counter-clockwise.
        let h = headings(&[-3.0, -4.0]).unwrap();
        assert!(h[1] > 0.0);
    }

    #[test]
    fn fibonacci_thousand_terms() {
        let f = fibonacci(1000);
        assert_eq!(&f[..8], &[1.0, 1.0, 2.0, 3.0, 5.0, 8.0, 13.0, 21.0]);
        assert!(f.iter().all(|n| n.is_finite()));
        let p = points(&f).unwrap();
        assert_eq!(p.len(), 1001);
        assert!(p.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
        // Ratios approach the golden ratio, so each turn approaches atan(phi).
        let h = headings(&f).unwrap();
        let phi = (1.0 + 5.0_f64.sqrt()) / 2.0;
        assert!((h[999] - h[998] - phi.atan()).abs() < 1e-12);
        // Both scales fit the whole thing in the box.
        for scale in [Scale::Linear, Scale::LogRadial] {
            let s = scale.apply(&p);
            let fit = Fit::new(&s, 800.0, 600.0, 20.0);
            for &q in &s {
                let (x, y) = fit.apply(q);
                assert!((19.99..=780.01).contains(&x) && (19.99..=580.01).contains(&y));
            }
        }
    }

    #[test]
    fn turns_are_relative_to_previous_segment() {
        // Heading accumulates: 2,2 -> 45°, then 2,2 again -> 90°.
        let h = headings(&[2.0, 2.0, 2.0]).unwrap();
        assert!((h[2] - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(points(&[]), Err(Error::Empty));
        assert_eq!(points(&[1.0, 0.0]), Err(Error::Zero(1)));
        assert_eq!(points(&[f64::NAN]), Err(Error::NotFinite(0)));
    }

    #[test]
    fn parses_commas_and_whitespace() {
        assert_eq!(parse_numbers("3, 4 -2\n5.5").unwrap(), vec![3.0, 4.0, -2.0, 5.5]);
        assert!(matches!(parse_numbers("1 x"), Err(Error::Parse { index: 1, .. })));
    }

    #[test]
    fn gradient_ends_are_fixed_and_distinct() {
        // Same first and last colours whatever the count.
        for total in [2, 10, 1000] {
            assert_eq!(color_at(0, total), gradient(0.0));
            assert_eq!(color_at(total - 1, total), gradient(1.0));
        }
        let [r0, g0, b0] = gradient(0.0);
        let [r1, g1, b1] = gradient(1.0);
        assert!(b0 > r0 && b0 > g0, "start should be blue: {:?}", gradient(0.0));
        assert!(r1 > g1 && r1 > b1, "end should be red: {:?}", gradient(1.0));
    }

    #[test]
    fn triangles_use_three_consecutive_corners() {
        let p = points(&[1.0, 1.0, 1.0]).unwrap();
        let t: Vec<_> = triangles(&p).collect();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0], [p[0], p[1], p[2]]);
        assert_eq!(t[1], [p[1], p[2], p[3]]);
        let svg = to_svg_styled(&p, 100.0, 100.0, None, Style { color: true, fill: true });
        assert_eq!(svg.matches("<polygon").count(), 2);
        assert_eq!(svg.matches("<line").count(), 3);
    }

    #[test]
    fn fit_keeps_drawing_inside_box() {
        let p = points(&[3.0, 4.0, -2.0, 5.0, 1.0]).unwrap();
        let fit = Fit::new(&p, 200.0, 100.0, 10.0);
        for &q in &p {
            let (x, y) = fit.apply(q);
            assert!((9.999..=190.001).contains(&x) && (9.999..=90.001).contains(&y), "{x},{y}");
        }
    }
}

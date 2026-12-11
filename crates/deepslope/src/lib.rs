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

/// The first `count` prime numbers: `2, 3, 5, 7, ...`
pub fn primes(count: usize) -> Vec<f64> {
    let mut found: Vec<u64> = Vec::with_capacity(count);
    let mut candidate = 2_u64;
    while found.len() < count {
        if found
            .iter()
            .take_while(|&&p| p * p <= candidate)
            .all(|&p| candidate % p != 0)
        {
            found.push(candidate);
        }
        candidate += 1;
    }
    found.into_iter().map(|p| p as f64).collect()
}

/// A built-in number list, chosen by name (e.g. from `--list`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Fibonacci,
    Primes,
}

impl List {
    pub const NAMES: &'static str = "fibonacci, primes";

    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "fibonacci" | "fib" => Some(List::Fibonacci),
            "primes" | "prime" => Some(List::Primes),
            _ => None,
        }
    }

    pub fn generate(self, count: usize) -> Vec<f64> {
        match self {
            List::Fibonacci => fibonacci(count),
            List::Primes => primes(count),
        }
    }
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

/// Render the polyline as a standalone SVG, scaled to fit `width` x `height`.
pub fn to_svg(points: &[Point], width: f64, height: f64) -> String {
    to_svg_with_caption(points, width, height, None)
}

/// Like `to_svg`, with an optional caption along the top (e.g. the sequence's
/// description). The drawing is moved down to make room for it.
pub fn to_svg_with_caption(points: &[Point], width: f64, height: f64, caption: Option<&str>) -> String {
    let top = if caption.is_some() { 28.0 } else { 0.0 };
    let fit = Fit::new(points, width, height - top, 20.0);
    let caption = caption
        .map(|c| {
            // SVG text doesn't wrap: shorten to roughly what fits (~7px a character).
            let max = ((width - 24.0) / 7.0).max(10.0) as usize;
            let c = if c.chars().count() > max {
                format!("{}…", c.chars().take(max - 1).collect::<String>())
            } else {
                c.to_string()
            };
            format!(
                "<text x=\"12\" y=\"20\" font-family=\"sans-serif\" font-size=\"14\" \
fill=\"#333\">{}</text>\n",
                xml_escape(&c)
            )
        })
        .unwrap_or_default();
    let path: Vec<String> = points
        .iter()
        .map(|&p| {
            let (x, y) = fit.apply(p);
            format!("{x:.2},{:.2}", y + top)
        })
        .collect();
    let (ox, oy) = fit.apply(Point { x: 0.0, y: 0.0 });
    let oy = oy + top;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
viewBox=\"0 0 {width} {height}\">\n\
<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n\
{caption}<polyline points=\"{}\" fill=\"none\" stroke=\"#1f6feb\" stroke-width=\"2\" \
stroke-linejoin=\"round\" stroke-linecap=\"round\"/>\n\
<circle cx=\"{ox:.2}\" cy=\"{oy:.2}\" r=\"4\" fill=\"#d1242f\"/>\n\
</svg>\n",
        path.join(" ")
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
    fn primes_thousand_terms() {
        let p = primes(1000);
        assert_eq!(&p[..10], &[2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0, 23.0, 29.0]);
        assert_eq!(p.len(), 1000);
        assert_eq!(p[999], 7919.0); // the 1000th prime
        assert_eq!(points(&p).unwrap().len(), 1001);
        assert_eq!(List::from_name("Primes"), Some(List::Primes));
        assert_eq!(List::from_name("fibonacci").map(|l| l.generate(3)), Some(vec![1.0, 1.0, 2.0]));
        assert_eq!(List::from_name("squares"), None);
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
    fn fit_keeps_drawing_inside_box() {
        let p = points(&[3.0, 4.0, -2.0, 5.0, 1.0]).unwrap();
        let fit = Fit::new(&p, 200.0, 100.0, 10.0);
        for &q in &p {
            let (x, y) = fit.apply(q);
            assert!((9.999..=190.001).contains(&x) && (9.999..=90.001).contains(&y), "{x},{y}");
        }
    }
}

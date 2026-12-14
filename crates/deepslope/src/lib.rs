//! DeepSlope core: turn a list of numbers into a drawing.
//!
//! Rules (agreed spec):
//! - Segment 0 starts at the origin and runs along +x with length `n0`.
//! - Segment `i >= 1` has length `ni` and turns by `atan(ni / n(i-1))`
//!   relative to the previous segment's direction. The previous number is the
//!   "run" and the current one is the "rise", so every turn is strictly within
//!   ±90°. A negative ratio turns clockwise.
//! - A zero draws a small dot (`ZERO_DOT_DIAMETER` pixels) where the path has
//!   got to. The next number then starts from that same point, heading along
//!   +x, as if it were the first number. See `Figure::new`.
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
    /// The number at this index was NaN or infinite.
    NotFinite(usize),
    /// A token could not be parsed as a number.
    Parse { index: usize, token: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Empty => write!(f, "the list of numbers is empty"),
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
/// Note: only the drawn segment is reversed. The heading in `Figure::new`
/// keeps its unflipped value, so the next turn is measured from it. To make
/// the flip carry forward, add `PI` to `heading` there when `n < 0`.
pub fn segment_length(n: f64) -> f64 {
    n
}

/// One straight piece of the path, drawn for the number at `index`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub from: Point,
    pub to: Point,
    pub index: usize,
}

/// A filled triangle (`Style::fill`): the start of one segment, the corner it
/// shares with the next, and the end of that next segment. `index` is the
/// number that completed it (the second segment's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub corners: [Point; 3],
    pub index: usize,
}

/// The dot a zero draws. `index` is the zero's place in the list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub center: Point,
    pub index: usize,
}

/// The size of a zero's dot on screen, in pixels, whatever the zoom.
pub const ZERO_DOT_DIAMETER: f64 = 6.0;

/// Everything to draw for a list of numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub segments: Vec<Segment>,
    pub triangles: Vec<Triangle>,
    pub circles: Vec<Circle>,
    /// How many numbers the list had (zeros included). Colours run from the
    /// first of them to the last; see `Figure::color`.
    pub terms: usize,
}

impl Figure {
    /// Apply the rule to `numbers`.
    ///
    /// Zeros: a zero draws a dot at the current position, and the next number
    /// starts from that same position heading along +x (its turn isn't
    /// measured from the segment before the zero). A zero straight after
    /// another zero dots the same spot again. Triangles never join segments
    /// across a zero.
    pub fn new(numbers: &[f64]) -> Result<Figure, Error> {
        if numbers.is_empty() {
            return Err(Error::Empty);
        }
        if let Some(i) = numbers.iter().position(|n| !n.is_finite()) {
            return Err(Error::NotFinite(i));
        }
        let origin = Point { x: 0.0, y: 0.0 };
        let mut fig = Figure {
            segments: Vec::new(),
            triangles: Vec::new(),
            circles: Vec::new(),
            terms: numbers.len(),
        };
        let mut pos = origin;
        let mut heading = 0.0_f64;
        // The previous number and segment since the last zero, if any.
        let mut prev: Option<(f64, Segment)> = None;
        for (index, &n) in numbers.iter().enumerate() {
            if n == 0.0 {
                fig.circles.push(Circle { center: pos, index });
                // Stay where we are; the next number starts a fresh heading.
                prev = None;
                continue;
            }
            // Keep the heading in [0, 2π). Left to grow, it reaches millions of
            // radians over a long list, where an f64 has fewer digits to spare
            // after the decimal point, and the rounding error in each turn grows
            // with it (see `closed_loops_return_to_the_start`).
            heading = match prev {
                Some((run, _)) => (heading + turn(run, n)).rem_euclid(std::f64::consts::TAU),
                None => 0.0,
            };
            let len = segment_length(n);
            let to = Point { x: pos.x + len * heading.cos(), y: pos.y + len * heading.sin() };
            let seg = Segment { from: pos, to, index };
            if let Some((_, last)) = prev {
                fig.triangles.push(Triangle { corners: [last.from, pos, to], index });
            }
            fig.segments.push(seg);
            pos = to;
            prev = Some((n, seg));
        }
        Ok(fig)
    }

    /// The colour for the number at `index`: the first number in the list is
    /// always the gradient's start colour and the last its end colour.
    pub fn color(&self, index: usize) -> [u8; 3] {
        color_at(index, self.terms)
    }

    /// Points that bound everything drawn (for fitting it to a window).
    pub fn extents(&self) -> Vec<Point> {
        let mut out = vec![Point { x: 0.0, y: 0.0 }];
        for s in &self.segments {
            out.push(s.from);
            out.push(s.to);
        }
        out.extend(self.circles.iter().map(|c| c.center));
        out
    }
}

/// The first `count` Fibonacci numbers, starting `1, 1, 2, 3, ...`
/// (OEIS A000045 starts with a 0, which here would only add a dot at the start).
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
    /// Colour each segment, triangle and circle along a start-to-end gradient.
    pub color: bool,
    /// Fill the triangle formed by each pair of neighbouring segments, and
    /// the inside of each zero's circle.
    pub fill: bool,
}

/// How opaque filled triangles are (0 to 1). They overlap a lot,
/// so they are see-through and the lines are drawn on top.
pub const FILL_OPACITY: f64 = 0.3;
/// Line colour when `Style::color` is off.
pub const PLAIN_LINE: [u8; 3] = [0x1f, 0x6f, 0xeb];
/// Start marker colour (black, so it never clashes with the gradient).
pub const START_MARK: [u8; 3] = [0x22, 0x22, 0x22];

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

/// Render the figure as a standalone SVG, scaled to fit `width` x `height`.
pub fn to_svg(fig: &Figure, width: f64, height: f64) -> String {
    to_svg_styled(fig, width, height, None, Style::default())
}

/// Like `to_svg`, with an optional caption along the top (e.g. the sequence's
/// description) and drawing options. The drawing moves down to make room for
/// the caption.
pub fn to_svg_styled(
    fig: &Figure,
    width: f64,
    height: f64,
    caption: Option<&str>,
    style: Style,
) -> String {
    let top = if caption.is_some() { 28.0 } else { 0.0 };
    let fit = Fit::new(&fig.extents(), width, height - top, 20.0);
    let screen = |p: Point| {
        let (x, y) = fit.apply(p);
        (x, y + top)
    };
    let color = |index: usize| hex(if style.color { fig.color(index) } else { PLAIN_LINE });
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
        body += &format!("<g fill-opacity=\"{FILL_OPACITY}\" stroke=\"none\">\n");
        for t in &fig.triangles {
            let [a, b, c] = t.corners.map(screen);
            body += &format!(
                "<polygon points=\"{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}\" fill=\"{}\"/>\n",
                a.0, a.1, b.0, b.1, c.0, c.1,
                color(t.index)
            );
        }
        body += "</g>\n";
    }
    body += "<g stroke-width=\"2\" stroke-linecap=\"round\" fill=\"none\">\n";
    for s in &fig.segments {
        let (a, b) = (screen(s.from), screen(s.to));
        body += &format!(
            "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{}\"/>\n",
            a.0, a.1, b.0, b.1,
            color(s.index)
        );
    }
    body += "</g>\n";
    let (ox, oy) = screen(Point { x: 0.0, y: 0.0 });
    body += &format!(
        "<circle cx=\"{ox:.2}\" cy=\"{oy:.2}\" r=\"4\" fill=\"{}\"/>\n",
        hex(START_MARK)
    );
    // Zero dots on top, so they show even over the start mark.
    for c in &fig.circles {
        let (x, y) = screen(c.center);
        body += &format!(
            "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{}\" fill=\"{}\"/>\n",
            ZERO_DOT_DIAMETER / 2.0,
            color(c.index)
        );
    }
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

    /// Screen units per world unit (for circle radii).
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// World point → screen point (y flipped so up is up).
    pub fn apply(&self, p: Point) -> (f64, f64) {
        (
            self.offset_x + p.x * self.scale,
            self.height - (self.offset_y + p.y * self.scale),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

    fn close(a: Point, x: f64, y: f64) {
        assert!((a.x - x).abs() < 1e-9 && (a.y - y).abs() < 1e-9, "{a:?} != ({x}, {y})");
    }

    /// The origin, then the end of each segment.
    fn points(numbers: &[f64]) -> Vec<Point> {
        let fig = Figure::new(numbers).unwrap();
        std::iter::once(Point { x: 0.0, y: 0.0 }).chain(fig.segments.iter().map(|s| s.to)).collect()
    }

    fn heading(s: &Segment) -> f64 {
        (s.to.y - s.from.y).atan2(s.to.x - s.from.x)
    }

    #[test]
    fn first_segment_runs_along_x() {
        let p = points(&[5.0]);
        close(p[0], 0.0, 0.0);
        close(p[1], 5.0, 0.0);
    }

    #[test]
    fn equal_numbers_turn_45_degrees_each_time() {
        // 1,1,1: headings 0°, 45°, 90°.
        let p = points(&[1.0, 1.0, 1.0]);
        let s = 0.5_f64.sqrt();
        close(p[2], 1.0 + s, s);
        close(p[3], 1.0 + s, s + 1.0);
    }

    #[test]
    fn three_four_is_a_3_4_5_turn() {
        // run 3, rise 4: segment 1 points along (3,4)/5 with length 4.
        close(points(&[3.0, 4.0])[2], 3.0 + 4.0 * 0.6, 4.0 * 0.8);
    }

    #[test]
    fn negative_ratio_turns_clockwise_and_negative_length_goes_backwards() {
        // 3 then -4: turn atan(-4/3) ≈ -53°, then drawn backwards with length 4.
        close(points(&[3.0, -4.0])[2], 3.0 - 4.0 * 0.6, 4.0 * 0.8);
        // A negative first number runs along -x.
        close(points(&[-5.0])[1], -5.0, 0.0);
        // Two negatives give a positive ratio: turn counter-clockwise (but the
        // second segment is drawn backwards, so check via a third number).
        let p = points(&[-3.0, -4.0]);
        close(p[2], -3.0 - 4.0 * 0.6, -4.0 * 0.8);
    }

    #[test]
    fn turns_are_relative_to_previous_segment() {
        // 2,2 -> 45°, then 2,2 again -> 90°.
        let fig = Figure::new(&[2.0, 2.0, 2.0]).unwrap();
        assert!((heading(&fig.segments[2]) - FRAC_PI_2).abs() < 1e-12);
        assert!((heading(&fig.segments[1]) - FRAC_PI_4).abs() < 1e-12);
    }

    #[test]
    fn zero_draws_dot_then_continues_along_x() {
        // 3, 4 then 0: a dot at the end of the 4; then 2 starts from that
        // same point along +x, and 2 then 2 turns 45°.
        let fig = Figure::new(&[3.0, 4.0, 0.0, 2.0, 2.0]).unwrap();
        assert_eq!(fig.circles.len(), 1);
        let c = fig.circles[0];
        close(c.center, 3.0 + 4.0 * 0.6, 4.0 * 0.8);
        assert_eq!(c.index, 2);
        let after = fig.segments[2];
        close(after.from, c.center.x, c.center.y);
        close(after.to, c.center.x + 2.0, c.center.y);
        assert_eq!(after.index, 3);
        assert!((heading(&fig.segments[3]) - FRAC_PI_4).abs() < 1e-12);
        // Triangles don't bridge the zero: one before, one after.
        assert_eq!(fig.triangles.len(), 2);
        assert_eq!(fig.triangles[1].index, 4);
    }

    #[test]
    fn zero_first_or_repeated() {
        let fig = Figure::new(&[0.0, 5.0, 0.0, 0.0, 1.0]).unwrap();
        assert_eq!(fig.circles.len(), 3);
        close(fig.circles[0].center, 0.0, 0.0); // first: at the origin
        close(fig.circles[1].center, 5.0, 0.0);
        close(fig.circles[2].center, 5.0, 0.0); // repeated: same spot
        close(fig.segments[0].from, 0.0, 0.0);
        close(fig.segments[1].from, 5.0, 0.0);
        close(fig.segments[1].to, 6.0, 0.0);
        assert_eq!(fig.terms, 5);
        // All zeros: nothing to draw, but not an error.
        assert!(Figure::new(&[0.0, 0.0]).unwrap().segments.is_empty());
    }

    #[test]
    fn fibonacci_thousand_terms() {
        let f = fibonacci(1000);
        assert_eq!(&f[..8], &[1.0, 1.0, 2.0, 3.0, 5.0, 8.0, 13.0, 21.0]);
        let fig = Figure::new(&f).unwrap();
        assert_eq!(fig.segments.len(), 1000);
        assert!(fig.segments.iter().all(|s| s.to.x.is_finite() && s.to.y.is_finite()));
        // Ratios approach the golden ratio, so each turn approaches atan(phi).
        let phi = (1.0 + 5.0_f64.sqrt()) / 2.0;
        let t = heading(&fig.segments[999]) - heading(&fig.segments[998]);
        let t = (t + std::f64::consts::TAU) % std::f64::consts::TAU;
        assert!((t - phi.atan()).abs() < 1e-9, "{t}");
        let ext = fig.extents();
        let fit = Fit::new(&ext, 800.0, 600.0, 20.0);
        for &q in &ext {
            let (x, y) = fit.apply(q);
            assert!((19.99..=780.01).contains(&x) && (19.99..=580.01).contains(&y));
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(Figure::new(&[]), Err(Error::Empty));
        assert_eq!(Figure::new(&[1.0, f64::NAN]), Err(Error::NotFinite(1)));
    }

    #[test]
    fn parses_commas_and_whitespace() {
        assert_eq!(parse_numbers("3, 4 -2\n5.5 0").unwrap(), vec![3.0, 4.0, -2.0, 5.5, 0.0]);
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
        let p = points(&[1.0, 1.0, 1.0]);
        let fig = Figure::new(&[1.0, 1.0, 1.0]).unwrap();
        assert_eq!(fig.triangles.len(), 2);
        assert_eq!(fig.triangles[0].corners, [p[0], p[1], p[2]]);
        assert_eq!(fig.triangles[1].corners, [p[1], p[2], p[3]]);
        let svg = to_svg_styled(&fig, 100.0, 100.0, None, Style { color: true, fill: true });
        assert_eq!(svg.matches("<polygon").count(), 2);
        assert_eq!(svg.matches("<line").count(), 3);
    }

    #[test]
    fn svg_draws_circles() {
        let fig = Figure::new(&[2.0, 0.0]).unwrap();
        let plain = to_svg(&fig, 100.0, 100.0);
        assert_eq!(plain.matches("<circle").count(), 2); // zero's dot + start mark
        assert!(plain.contains(&format!("r=\"{}\"", ZERO_DOT_DIAMETER / 2.0)));
    }

    #[test]
    fn fit_keeps_drawing_inside_box() {
        let fig = Figure::new(&[3.0, 4.0, -2.0, 5.0, 0.0, 1.0]).unwrap();
        let ext = fig.extents();
        let fit = Fit::new(&ext, 200.0, 100.0, 10.0);
        for &q in &ext {
            let (x, y) = fit.apply(q);
            assert!((9.999..=190.001).contains(&x) && (9.999..=90.001).contains(&y), "{x},{y}");
        }
    }

    /// Sequences whose drawing, mathematically, comes back exactly to the
    /// origin, repeated to about 80,000 terms. Every term adds a little
    /// rounding error (atan, cos and sin are not exact), so the end point is
    /// never exactly (0, 0). The test checks the miss stays at the size of
    /// rounding error: under 1e-13 of the total path length (currently about
    /// 1e-16). When the heading was allowed to grow without bound, the miss
    /// grew with the square of the number of terms and was about 1e-12 here.
    #[test]
    fn closed_loops_return_to_the_start() {
        const TERMS: usize = 80_000;
        let patterns: [(&str, &[f64]); 9] = [
            // c, c, c, ...: every turn is 45°, a regular octagon every 8 terms.
            ("1", &[1.0]),
            ("7", &[7.0]),
            // Negative lengths: the octagon drawn backwards.
            ("-3", &[-3.0]),
            // a, b, a, b, ...: turns atan(b/a) and atan(a/b) add up to 90°, so
            // every pair is the previous pair turned a quarter, and four pairs
            // close. The angles here are not simple fractions of a turn.
            ("2, 1", &[2.0, 1.0]),
            ("3, 4", &[3.0, 4.0]),
            ("-2, 1", &[-2.0, 1.0]),
            // Very sharp and very shallow turns.
            ("1, 1000", &[1.0, 1000.0]),
            ("1e15, 1", &[1e15, 1.0]),
            // A zero starts a fresh +x heading from the same point, so an
            // octagon followed by a zero closes too.
            ("octagon, 0", &[5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 0.0]),
        ];
        for (name, pattern) in patterns {
            // Each pattern closes after 8 non-zero terms (9 with the zero);
            // stop on a whole loop.
            let period = if pattern.contains(&0.0) { 9 } else { 8 };
            let numbers: Vec<f64> =
                pattern.iter().copied().cycle().take(TERMS / period * period).collect();
            let fig = Figure::new(&numbers).unwrap();
            let end = fig.segments.last().unwrap().to;
            let miss = end.x.hypot(end.y);
            let path: f64 = numbers.iter().map(|n| n.abs()).sum();
            assert!(miss <= 1e-13 * path, "{name}: ends {miss:e} from the start, path {path:e}");
            // After one loop it is already back (to rounding).
            let one = Figure::new(&numbers[..period]).unwrap().segments.last().unwrap().to;
            let loop_path: f64 = numbers[..period].iter().map(|n| n.abs()).sum();
            assert!(one.x.hypot(one.y) <= 1e-15 * loop_path, "{name}: one loop ends at {one:?}");
        }
    }
}

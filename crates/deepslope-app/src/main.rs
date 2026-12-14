//! DeepSlope native viewer.
//!
//! Usage:
//!   deepslope                     the default demo: first 1000 Fibonacci numbers
//!   deepslope 3 4 -2 5            numbers as arguments
//!   deepslope --oeisid A000045    a sequence fetched from oeis.org (its b-file)
//!   --count 50                    how many terms of --oeisid / --ec (default 1000)
//!   deepslope fib 50              the first 50 Fibonacci numbers (built in, offline)
//!   deepslope --ec                y of G, 2G, 3G, ... on a toy elliptic curve
//!   deepslope -f numbers.txt      numbers from a file (whitespace/comma separated)
//!   echo "3 4 -2 5" | deepslope - numbers from stdin
//!   deepslope --svg out.svg 3 4   write an SVG instead of opening a window
//!   --color                       colour segments from blue (first) to red (last)
//!   --fill                        fill the triangles between neighbouring
//!                                 segments
//!
//! A zero in the list draws a small dot, and the next number heads along +x
//! from there (see `deepslope::Figure::new`).
//!
//! In the window you can edit the input and toggle colour and fill; it redraws.
//! Typing `oeis <id>` fetches the sequence when you press Enter.
//!
//! OEIS sequences: the sequence stops before the first term too large for f64 (see `deepslope::oeis::parse_bfile`).

mod batch;

use deepslope::{oeis, Figure, Point};
use eframe::egui;
use std::collections::HashMap;
use std::io::Read;

const USAGE: &str = "\
Draw a 'relative slope' path from a list of numbers. A zero draws a small dot,
and the next number heads along +x from there.

Usage:
  deepslope [OPTIONS] [NUMBERS...]

Input (pick one; with none, the first 1000 Fibonacci numbers are drawn):
  NUMBERS...           numbers as arguments, e.g. 3 4 -2 5
  fib N                the first N Fibonacci numbers (built in, works offline)
  --oeisid ID          a sequence from oeis.org, e.g. A000045, A45 or 45
  --ec                 y of G, 2G, 3G, ... on the toy elliptic curve
                       y^2 = x^3 + 7 (mod 1051), G = (3, 385)
  -f FILE              numbers from a file (separated by spaces, commas or newlines)
  -                    numbers from standard input

Options:
  --count N            how many terms of --oeisid or --ec to draw (default 1000)
  --color              colour the path from blue (first segment) to red (last)
  --fill               fill the triangle made by each pair of neighbouring segments
  --svg FILE           write an SVG picture instead of opening a window

Batch (many OEIS sequences at once):
  --oeisids LIST       render OEIS sequences: a comma-separated list of ids
                       and inclusive ranges, e.g. A000045,A000108,A2487-A2490.
                       START- means from START to the last sequence; - means
                       all of them. Needs --svg DIR (an existing directory);
                       writes DIR/A000045.svg etc., skipping files already
                       there. Works with --count, --color and --fill.
  --jobs N             download threads for --oeisids (default 4)
  -h, --help           show this help
";

const DEFAULT_INPUT: &str = "fib 1000";
const DEFAULT_COUNT: usize = 1000;

/// Fetched OEIS sequences, by normalised id.
type OeisCache = HashMap<String, oeis::Sequence>;

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return Ok(());
    }

    let ec = take_flag(&mut args, "--ec");
    let style = deepslope::Style {
        color: take_flag(&mut args, "--color"),
        fill: take_flag(&mut args, "--fill"),
    };
    let svg_out = take_option(&mut args, "--svg")?;
    let file = take_option(&mut args, "-f")?;
    let oeis_id = take_option(&mut args, "--oeisid")?;
    let count = take_option(&mut args, "--count")?;
    let oeids = take_option(&mut args, "--oeisids")?;
    let jobs = take_option(&mut args, "--jobs")?;
    if let Some(bad) = args.iter().find(|a| a.starts_with("--")) {
        return Err(format!("unknown option {bad} (try --help)").into());
    }

    let count = match count {
        None => DEFAULT_COUNT,
        Some(_) if oeis_id.is_none() && !ec && oeids.is_none() => {
            return Err("--count only works with --oeisid, --oeisids or --ec".into())
        }
        Some(c) => c.parse().map_err(|_| format!("--count needs a whole number, got {c:?}"))?,
    };
    if ec && oeis_id.is_some() {
        return Err("use either --ec or --oeisid, not both".into());
    }
    if jobs.is_some() && oeids.is_none() {
        return Err("--jobs only works with --oeisids".into());
    }
    if let Some(oeids) = oeids {
        if ec || oeis_id.is_some() || file.is_some() || !args.is_empty() {
            return Err("--oeisids can't be combined with other input".into());
        }
        let ranges = batch::parse_ids(&oeids)?;
        let dir = svg_out.ok_or("--oeisids needs --svg DIR, a directory to write the pictures to")?;
        let dir = batch::check_dir(&dir)?;
        let jobs = match jobs {
            None => 4,
            Some(j) => match j.parse::<usize>() {
                Ok(n) if n > 0 => n,
                _ => return Err(format!("--jobs needs a whole number above 0, got {j:?}").into()),
            },
        };
        return Ok(batch::run(ranges, &dir, count, style, jobs)?);
    }
    let mut cache = OeisCache::new();
    let text = if ec {
        format!("ec {count}")
    } else if let Some(id) = oeis_id {
        let id = oeis::normalize_id(&id).map_err(|e| e.to_string())?;
        cache.insert(id.clone(), fetch_oeis(&id)?);
        format!("oeis {id} {count}")
    } else if let Some(path) = file {
        std::fs::read_to_string(path)?
    } else if args.len() == 1 && args[0] == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        s
    } else if args.is_empty() {
        DEFAULT_INPUT.to_string()
    } else {
        args.join(" ")
    };

    if let Some(path) = svg_out {
        let drawing = compute(&text, &cache)?;
        if !drawing.note.is_empty() {
            eprintln!("{}", drawing.note);
        }
        let svg = deepslope::to_svg_styled(
            &drawing.figure,
            800.0,
            600.0,
            drawing.caption.as_deref(),
            style,
        );
        std::fs::write(&path, svg)?;
        eprintln!("wrote {path}");
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DeepSlope")
            .with_inner_size([900.0, 700.0]),
        ..Default::default()
    };
    eframe::run_native(
        "DeepSlope",
        options,
        Box::new(move |_cc| Ok(Box::new(Viewer::new(text.trim().to_string(), style, cache)))),
    )?;
    Ok(())
}

/// Download and parse an OEIS b-file. Blocking; the web version will need its
/// own (async) fetch but can reuse `oeis::bfile_url` and `oeis::parse_bfile`.
fn fetch_oeis(id: &str) -> Result<oeis::Sequence, String> {
    fetch_oeis_with(&new_agent(), id).map_err(|e| e.to_string())
}

/// An HTTP agent that hands back error statuses as responses, so a 429's
/// `Retry-After` header can be read.
pub fn new_agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).build().new_agent()
}

/// Why a fetch failed: `NotFound` (no such sequence) is told apart so a batch
/// run can tell when it has gone past the last sequence.
#[derive(Debug)]
pub enum FetchError {
    NotFound(String),
    /// The sequence exists but has no terms yet (e.g. an "allocated" number).
    NoTerms(String),
    /// OEIS answered "429 Too Many Requests". Holds its `Retry-After` wait,
    /// when it gave one in seconds.
    RateLimited(Option<std::time::Duration>),
    Other(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::NotFound(id) => write!(f, "{id} was not found on OEIS"),
            FetchError::NoTerms(id) => write!(f, "{id} has no terms yet"),
            FetchError::RateLimited(Some(d)) => write!(
                f,
                "OEIS says too many requests (429); try again in {} seconds",
                d.as_secs()
            ),
            FetchError::RateLimited(None) => {
                write!(f, "OEIS says too many requests (429); try again in a minute")
            }
            FetchError::Other(e) => f.write_str(e),
        }
    }
}

/// GET `url` as text, sorting out 404 and 429 from other failures.
fn get_text(agent: &ureq::Agent, url: &str, id: &str) -> Result<String, FetchError> {
    let mut response = agent
        .get(url)
        .header("User-Agent", "deepslope")
        .call()
        .map_err(|e| FetchError::Other(format!("could not fetch {id} from OEIS: {e}")))?;
    match response.status().as_u16() {
        200..=299 => {}
        404 => return Err(FetchError::NotFound(id.to_string())),
        429 => {
            let wait = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(std::time::Duration::from_secs);
            return Err(FetchError::RateLimited(wait));
        }
        code => return Err(FetchError::Other(format!("could not fetch {id} from OEIS: HTTP {code}"))),
    }
    response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| FetchError::Other(format!("could not read {id} from OEIS: {e}")))
}

/// `fetch_oeis` with a shared HTTP agent (reuses connections across threads).
/// Use an agent from `new_agent`.
pub fn fetch_oeis_with(agent: &ureq::Agent, id: &str) -> Result<oeis::Sequence, FetchError> {
    let text = get_text(agent, &oeis::bfile_url(id), id)?;
    let mut seq = oeis::parse_bfile(&text).map_err(|e| match e {
        oeis::OeisError::NoTerms => FetchError::NoTerms(id.to_string()),
        e => FetchError::Other(format!("{id}: {e}")),
    })?;
    // The description is nice to have: if it can't be fetched, draw anyway.
    // But a 429 here counts, so a batch run slows down instead of drawing
    // pictures without their descriptions.
    seq.name = match get_text(agent, &oeis::json_url(id), id) {
        Ok(json) => oeis::parse_name(&json),
        Err(e @ FetchError::RateLimited(_)) => return Err(e),
        Err(_) => None,
    };
    Ok(seq)
}

struct Drawing {
    figure: Figure,
    /// Extra information for the user, e.g. that a sequence ran short.
    note: String,
    /// A title for the picture, e.g. an OEIS sequence's id and description.
    caption: Option<String>,
}

/// What an `oeis <id> [count]` input refers to.
fn parse_oeis_input(text: &str) -> Option<Result<(String, usize), String>> {
    let mut words = text.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("oeis") {
        return None;
    }
    Some((|| {
        let id = words.next().ok_or("write it as: oeis A000045 1000")?;
        let id = oeis::normalize_id(id).map_err(|e| e.to_string())?;
        let count = match words.next() {
            None => DEFAULT_COUNT,
            Some(c) => c.parse().map_err(|_| format!("oeis needs a count, got {c:?}"))?,
        };
        if words.next().is_some() {
            return Err("write it as: oeis A000045 1000".into());
        }
        Ok((id, count))
    })())
}

/// Input text → figure. `fib N`, `ec [N]` or `oeis ID [N]` means the first
/// N terms of that sequence (OEIS ones must already be in `cache`); anything
/// else is a list of numbers.
fn compute(text: &str, cache: &OeisCache) -> Result<Drawing, String> {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or("");
    let mut note = String::new();
    let mut caption = None;
    let numbers = if let Some(parsed) = parse_oeis_input(text) {
        let (id, count) = parsed?;
        let seq = cache.get(&id).ok_or_else(|| format!("press Enter to fetch {id} from OEIS"))?;
        let mut parts = vec![format!("OEIS {id}")];
        if seq.numbers.len() < count {
            parts.push(format!("only {} usable terms available", seq.numbers.len()));
            if seq.stopped_at_huge_term {
                parts.push("later terms are too large to draw".into());
            }
        }
        note = parts.join("; ");
        caption = Some(match &seq.name {
            Some(name) => format!("{id}: {name}"),
            None => id.clone(),
        });
        seq.numbers.iter().copied().take(count).collect()
    } else if first == "fib" {
        let n: usize = match (words.next(), words.next()) {
            (Some(n), None) => n.parse().map_err(|_| format!("{first} needs a count, got {n:?}"))?,
            _ => return Err(format!("write it as: {first} 1000")),
        };
        deepslope::fibonacci(n)
    } else if first == "ec" {
        let n: usize = match (words.next(), words.next()) {
            (None, _) => DEFAULT_COUNT,
            (Some(n), None) => n.parse().map_err(|_| format!("ec needs a count, got {n:?}"))?,
            _ => return Err("write it as: ec 1000".into()),
        };
        let (gx, gy) = deepslope::ec::TOY_G;
        let c = deepslope::ec::TOY;
        caption = Some(format!(
            "Toy elliptic curve y² = x³ + {} (mod {}): y of G, 2G, 3G, … with G = ({gx}, {gy})",
            c.b, c.p
        ));
        note = format!(
            "{} points; the pattern repeats every {} terms",
            deepslope::ec::TOY_ORDER,
            deepslope::ec::TOY_ORDER - 1
        );
        deepslope::ec::toy_sequence(n)
    } else {
        deepslope::parse_numbers(text).map_err(|e| e.to_string())?
    };
    let figure = Figure::new(&numbers).map_err(|e| e.to_string())?;
    Ok(Drawing { figure, note, caption })
}

/// Remove a value-less `flag` from `args`; true if it was there.
fn take_flag(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != flag);
    args.len() != before
}

/// Remove `flag value` from `args` and return the value, if present.
fn take_option(args: &mut Vec<String>, flag: &str) -> Result<Option<String>, String> {
    match args.iter().position(|a| a == flag) {
        None => Ok(None),
        Some(i) if i + 1 < args.len() => {
            let v = args.remove(i + 1);
            args.remove(i);
            Ok(Some(v))
        }
        Some(_) => Err(format!("{flag} needs a value")),
    }
}

struct Viewer {
    style: deepslope::Style,
    text: String,
    cache: OeisCache,
    result: Result<Drawing, String>,
}

impl Viewer {
    fn new(text: String, style: deepslope::Style, cache: OeisCache) -> Self {
        let result = compute(&text, &cache);
        Viewer { style, text, cache, result }
    }

    /// On Enter: fetch an OEIS sequence we don't have yet.
    fn fetch_if_needed(&mut self) {
        let Some(Ok((id, _))) = parse_oeis_input(&self.text) else { return };
        if self.cache.contains_key(&id) {
            return;
        }
        match fetch_oeis(&id) {
            Ok(seq) => {
                self.cache.insert(id, seq);
                self.result = compute(&self.text, &self.cache);
            }
            Err(e) => self.result = Err(e),
        }
    }
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("input").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Numbers:");
                let edit = egui::TextEdit::singleline(&mut self.text)
                    .desired_width(ui.available_width() - 160.0)
                    .hint_text("e.g. 3 4 -2 5, fib 1000, ec 1000 or oeis A000045");
                let response = ui.add(edit);
                if response.changed() {
                    self.result = compute(&self.text, &self.cache);
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.fetch_if_needed();
                }
                ui.checkbox(&mut self.style.color, "Color");
                ui.checkbox(&mut self.style.fill, "Fill");
            });
            if let Ok(Drawing { caption: Some(c), .. }) = &self.result {
                ui.add(egui::Label::new(egui::RichText::new(c).strong()).wrap());
            }
            match &self.result {
                Ok(d) => {
                    let mut status = format!("{} segments", d.figure.segments.len());
                    if !d.figure.circles.is_empty() {
                        status += &format!(", {} zeros", d.figure.circles.len());
                    }
                    if !d.note.is_empty() {
                        status += &format!(" ({})", d.note);
                    }
                    ui.label(status)
                }
                Err(e) => ui.colored_label(egui::Color32::RED, e),
            };
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::WHITE))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let Ok(drawing) = &self.result else { return };
                let fig = &drawing.figure;
                let fit = deepslope::Fit::new(
                    &fig.extents(),
                    rect.width() as f64,
                    rect.height() as f64,
                    24.0,
                );
                let to_screen = |p: Point| {
                    let (x, y) = fit.apply(p);
                    egui::pos2(rect.left() + x as f32, rect.top() + y as f32)
                };
                let color_of = |index: usize| {
                    if self.style.color { fig.color(index) } else { deepslope::PLAIN_LINE }
                };
                let solid = |index: usize| {
                    let [r, g, b] = color_of(index);
                    egui::Color32::from_rgb(r, g, b)
                };
                let alpha = (deepslope::FILL_OPACITY * 255.0).round() as u8;
                let see_through = |index: usize| {
                    let [r, g, b] = color_of(index);
                    egui::Color32::from_rgba_unmultiplied(r, g, b, alpha)
                };
                let painter = ui.painter_at(rect);
                if self.style.fill {
                    // One mesh for all triangles: fast even with thousands.
                    let mut mesh = egui::Mesh::default();
                    for t in &fig.triangles {
                        let base = mesh.vertices.len() as u32;
                        for &p in &t.corners {
                            mesh.colored_vertex(to_screen(p), see_through(t.index));
                        }
                        mesh.add_triangle(base, base + 1, base + 2);
                    }
                    painter.add(egui::Shape::mesh(mesh));
                }
                for s in &fig.segments {
                    painter.line_segment(
                        [to_screen(s.from), to_screen(s.to)],
                        egui::Stroke::new(1.5, solid(s.index)),
                    );
                }
                if fig.segments.len() <= 200 {
                    // Corner marks, kept smaller than zero dots.
                    for s in &fig.segments {
                        painter.circle_filled(to_screen(s.to), 1.5, solid(s.index));
                    }
                }
                let [r, g, b] = deepslope::START_MARK;
                painter.circle_filled(
                    to_screen(Point { x: 0.0, y: 0.0 }),
                    4.0,
                    egui::Color32::from_rgb(r, g, b),
                );
                // Zero dots on top, a fixed size whatever the zoom.
                let dot = (deepslope::ZERO_DOT_DIAMETER / 2.0) as f32;
                for c in &fig.circles {
                    painter.circle_filled(to_screen(c.center), dot, solid(c.index));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// Serve one canned HTTP response on a local port; returns its URL.
    fn serve_once(response: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = std::io::Read::read(&mut stream, &mut buf);
            stream.write_all(response.as_bytes()).unwrap();
        });
        format!("http://{addr}/")
    }

    #[test]
    fn http_429_is_rate_limited_with_retry_after() {
        let url = serve_once(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 7\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        match get_text(&new_agent(), &url, "A000001") {
            Err(FetchError::RateLimited(Some(d))) => assert_eq!(d.as_secs(), 7),
            other => panic!("expected RateLimited(7s), got {other:?}"),
        }
        let url = serve_once("HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert!(matches!(get_text(&new_agent(), &url, "A1"), Err(FetchError::RateLimited(None))));
    }

    #[test]
    fn http_404_and_200() {
        let url = serve_once("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert!(matches!(get_text(&new_agent(), &url, "A1"), Err(FetchError::NotFound(_))));
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n1 5\n");
        assert_eq!(get_text(&new_agent(), &url, "A1").unwrap(), "1 5\n");
    }
}

//! DeepSlope native viewer.
//!
//! Usage:
//!   deepslope                     the default demo: first 1000 Fibonacci numbers
//!   deepslope 3 4 -2 5            numbers as arguments
//!   deepslope --oeis A000045      a sequence fetched from oeis.org (its b-file)
//!   --count 50                    how many terms of --oeis / --ec (default 1000)
//!   deepslope fib 50              the first 50 Fibonacci numbers (built in, offline)
//!   deepslope --ec                y of G, 2G, 3G, ... on a toy elliptic curve
//!   deepslope -f numbers.txt      numbers from a file (whitespace/comma separated)
//!   echo "3 4 -2 5" | deepslope - numbers from stdin
//!   deepslope --svg out.svg 3 4   write an SVG instead of opening a window
//!   --scale linear|log            how to fit the picture (default: log)
//!   --color                       colour segments from blue (first) to red (last)
//!   --fill                        fill the triangle between neighbouring segments
//!
//! In the window you can edit the input and switch the scale; it redraws.
//! Typing `oeis <id>` fetches the sequence when you press Enter.
//!
//! OEIS sequences: zero terms are skipped, and the sequence stops before the
//! first term too large for f64 (see `deepslope::oeis::parse_bfile`).

use deepslope::{oeis, Point, Scale};
use eframe::egui;
use std::collections::HashMap;
use std::io::Read;

const USAGE: &str = "\
Draw a 'relative slope' path from a list of nonzero numbers.

Usage:
  deepslope [OPTIONS] [NUMBERS...]

Input (pick one; with none, the first 1000 Fibonacci numbers are drawn):
  NUMBERS...           numbers as arguments, e.g. 3 4 -2 5
  fib N                the first N Fibonacci numbers (built in, works offline)
  --oeis ID            a sequence from oeis.org, e.g. A000045, A45 or 45
  --ec                 y of G, 2G, 3G, ... on the toy elliptic curve
                       y^2 = x^3 + 7 (mod 1051), G = (3, 385)
  -f FILE              numbers from a file (separated by spaces, commas or newlines)
  -                    numbers from standard input

Options:
  --count N            how many terms of --oeis or --ec to draw (default 1000)
  --scale log|linear   how to fit the picture to the window
                       (default log; linear for --ec)
  --color              colour the path from blue (first segment) to red (last)
  --fill               fill the triangle made by each pair of neighbouring segments
  --svg FILE           write an SVG picture instead of opening a window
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
    let oeis_id = take_option(&mut args, "--oeis")?;
    let count = take_option(&mut args, "--count")?;
    let scale = match take_option(&mut args, "--scale")?.as_deref() {
        // --ec values stay between 1 and 1050, so true proportions suit it.
        None if ec => Scale::Linear,
        None | Some("log") => Scale::LogRadial,
        Some("linear") => Scale::Linear,
        Some(other) => return Err(format!("unknown scale {other:?}: use linear or log").into()),
    };

    if let Some(bad) = args.iter().find(|a| a.starts_with("--")) {
        return Err(format!("unknown option {bad} (try --help)").into());
    }

    let count = match count {
        None => DEFAULT_COUNT,
        Some(_) if oeis_id.is_none() && !ec => {
            return Err("--count only works with --oeis or --ec".into())
        }
        Some(c) => c.parse().map_err(|_| format!("--count needs a whole number, got {c:?}"))?,
    };
    if ec && oeis_id.is_some() {
        return Err("use either --ec or --oeis, not both".into());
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
            &scale.apply(&drawing.points),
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
        Box::new(move |_cc| Ok(Box::new(Viewer::new(text.trim().to_string(), scale, style, cache)))),
    )?;
    Ok(())
}

/// Download and parse an OEIS b-file. Blocking; the web version will need its
/// own (async) fetch but can reuse `oeis::bfile_url` and `oeis::parse_bfile`.
fn fetch_oeis(id: &str) -> Result<oeis::Sequence, String> {
    let url = oeis::bfile_url(id);
    let text = ureq::get(&url)
        .header("User-Agent", "deepslope")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => format!("{id} was not found on OEIS"),
            e => format!("could not fetch {id} from OEIS: {e}"),
        })?
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("could not read {id} from OEIS: {e}"))?;
    let mut seq = oeis::parse_bfile(&text).map_err(|e| format!("{id}: {e}"))?;
    // The description is nice to have: if it can't be fetched, draw anyway.
    seq.name = ureq::get(&oeis::json_url(id))
        .header("User-Agent", "deepslope")
        .call()
        .ok()
        .and_then(|mut r| r.body_mut().read_to_string().ok())
        .and_then(|json| oeis::parse_name(&json));
    Ok(seq)
}

struct Drawing {
    points: Vec<Point>,
    /// Extra information for the user, e.g. skipped zeros.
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

/// Input text → polyline. `fib N`, `ec [N]` or `oeis ID [N]` means the first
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
        if seq.zeros_skipped > 0 {
            parts.push(format!("{} zero terms skipped", seq.zeros_skipped));
        }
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
    let points = deepslope::points(&numbers).map_err(|e| e.to_string())?;
    Ok(Drawing { points, note, caption })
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
    scale: Scale,
    cache: OeisCache,
    result: Result<Drawing, String>,
}

impl Viewer {
    fn new(text: String, scale: Scale, style: deepslope::Style, cache: OeisCache) -> Self {
        let result = compute(&text, &cache);
        Viewer { style, text, scale, cache, result }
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
                    .desired_width(ui.available_width() - 400.0)
                    .hint_text("e.g. 3 4 -2 5, fib 1000, ec 1000 or oeis A000045");
                let response = ui.add(edit);
                if response.changed() {
                    self.result = compute(&self.text, &self.cache);
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.fetch_if_needed();
                }
                ui.label("Scale:");
                ui.selectable_value(&mut self.scale, Scale::LogRadial, "Log");
                ui.selectable_value(&mut self.scale, Scale::Linear, "Linear");
                ui.checkbox(&mut self.style.color, "Color");
                ui.checkbox(&mut self.style.fill, "Fill");
            });
            if let Ok(Drawing { caption: Some(c), .. }) = &self.result {
                ui.add(egui::Label::new(egui::RichText::new(c).strong()).wrap());
            }
            match &self.result {
                Ok(d) if d.note.is_empty() => {
                    ui.label(format!("{} segments", d.points.len().saturating_sub(1)))
                }
                Ok(d) => ui.label(format!("{} segments ({})", d.points.len().saturating_sub(1), d.note)),
                Err(e) => ui.colored_label(egui::Color32::RED, e),
            };
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::WHITE))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let Ok(drawing) = &self.result else { return };
                if drawing.points.is_empty() {
                    return;
                }
                let pts = self.scale.apply(&drawing.points);
                let fit = deepslope::Fit::new(&pts, rect.width() as f64, rect.height() as f64, 24.0);
                let to_screen = |p: Point| {
                    let (x, y) = fit.apply(p);
                    egui::pos2(rect.left() + x as f32, rect.top() + y as f32)
                };
                let line: Vec<egui::Pos2> = pts.iter().map(|&p| to_screen(p)).collect();
                let rgb = |[r, g, b]: [u8; 3]| egui::Color32::from_rgb(r, g, b);
                let plain = rgb(deepslope::PLAIN_LINE);
                let painter = ui.painter_at(rect);
                if self.style.fill {
                    // One mesh for all triangles: fast even with thousands.
                    let total = line.len().saturating_sub(2);
                    let alpha = (deepslope::FILL_OPACITY * 255.0).round() as u8;
                    let mut mesh = egui::Mesh::default();
                    for (i, tri) in line.windows(3).enumerate() {
                        let [r, g, b] = if self.style.color {
                            deepslope::color_at(i, total)
                        } else {
                            deepslope::PLAIN_LINE
                        };
                        let color = egui::Color32::from_rgba_unmultiplied(r, g, b, alpha);
                        let base = mesh.vertices.len() as u32;
                        for &p in tri {
                            mesh.colored_vertex(p, color);
                        }
                        mesh.add_triangle(base, base + 1, base + 2);
                    }
                    painter.add(egui::Shape::mesh(mesh));
                }
                if self.style.color {
                    let total = line.len().saturating_sub(1);
                    for (i, w) in line.windows(2).enumerate() {
                        let color = rgb(deepslope::color_at(i, total));
                        painter.line_segment([w[0], w[1]], egui::Stroke::new(1.5, color));
                    }
                } else {
                    painter.add(egui::Shape::line(line.clone(), egui::Stroke::new(1.5, plain)));
                }
                if line.len() <= 200 {
                    let total = line.len() - 1;
                    for (i, &p) in line.iter().enumerate().skip(1) {
                        let color = if self.style.color {
                            rgb(deepslope::color_at(i - 1, total))
                        } else {
                            plain
                        };
                        painter.circle_filled(p, 2.5, color);
                    }
                }
                painter.circle_filled(line[0], 5.0, rgb(deepslope::START_MARK));
            });
    }
}

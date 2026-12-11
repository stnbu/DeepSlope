//! DeepSlope native viewer.
//!
//! Usage:
//!   deepslope                     the default demo: first 1000 Fibonacci numbers
//!   deepslope 3 4 -2 5            numbers as arguments
//!   deepslope --list primes       a built-in list: fibonacci or primes
//!   --count 50                    how many terms of --list (default 1000)
//!   deepslope fib 50              the first 50 Fibonacci numbers (also: primes 50)
//!   deepslope -f numbers.txt      numbers from a file (whitespace/comma separated)
//!   echo "3 4 -2 5" | deepslope - numbers from stdin
//!   deepslope --svg out.svg 3 4   write an SVG instead of opening a window
//!   --scale linear|log            how to fit the picture (default: log)
//!
//! In the window you can edit the input and switch the scale; it redraws.

use deepslope::{Point, Scale};
use eframe::egui;
use std::io::Read;

const DEFAULT_INPUT: &str = "fib 1000";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    let svg_out = take_option(&mut args, "--svg")?;
    let file = take_option(&mut args, "-f")?;
    let list = take_option(&mut args, "--list")?;
    let count = take_option(&mut args, "--count")?;
    let scale = match take_option(&mut args, "--scale")?.as_deref() {
        None | Some("log") => Scale::LogRadial,
        Some("linear") => Scale::Linear,
        Some(other) => return Err(format!("unknown scale {other:?}: use linear or log").into()),
    };

    if count.is_some() && list.is_none() {
        return Err("--count only works with --list".into());
    }
    let text = if let Some(name) = list {
        let list = deepslope::List::from_name(&name)
            .ok_or_else(|| format!("unknown list {name:?}: use {}", deepslope::List::NAMES))?;
        let count = count.as_deref().unwrap_or("1000");
        count.parse::<usize>().map_err(|_| format!("--count needs a whole number, got {count:?}"))?;
        let word = match list {
            deepslope::List::Fibonacci => "fib",
            deepslope::List::Primes => "primes",
        };
        format!("{word} {count}")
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
        let pts = compute(&text)?;
        std::fs::write(&path, deepslope::to_svg(&scale.apply(&pts), 800.0, 600.0))?;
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
        Box::new(move |_cc| Ok(Box::new(Viewer::new(text.trim().to_string(), scale)))),
    )?;
    Ok(())
}

/// Input text → polyline. `fib N` or `primes N` means the first N terms of
/// that built-in list; anything else is a list of numbers.
fn compute(text: &str) -> Result<Vec<Point>, String> {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or("");
    let numbers = if let Some(list) = deepslope::List::from_name(first) {
        let n: usize = match (words.next(), words.next()) {
            (Some(n), None) => n.parse().map_err(|_| format!("{first} needs a count, got {n:?}"))?,
            _ => return Err(format!("write it as: {first} 1000")),
        };
        list.generate(n)
    } else {
        deepslope::parse_numbers(text).map_err(|e| e.to_string())?
    };
    deepslope::points(&numbers).map_err(|e| e.to_string())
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
    text: String,
    scale: Scale,
    result: Result<Vec<Point>, String>,
}

impl Viewer {
    fn new(text: String, scale: Scale) -> Self {
        let result = compute(&text);
        Viewer { text, scale, result }
    }
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("input").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Numbers:");
                let edit = egui::TextEdit::singleline(&mut self.text)
                    .desired_width(ui.available_width() - 260.0)
                    .hint_text("e.g. 3 4 -2 5, fib 1000 or primes 1000");
                if ui.add(edit).changed() {
                    self.result = compute(&self.text);
                }
                ui.label("Scale:");
                ui.selectable_value(&mut self.scale, Scale::LogRadial, "Log");
                ui.selectable_value(&mut self.scale, Scale::Linear, "Linear");
            });
            match &self.result {
                Ok(p) => ui.label(format!("{} segments", p.len().saturating_sub(1))),
                Err(e) => ui.colored_label(egui::Color32::RED, e),
            };
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::WHITE))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let Ok(pts) = &self.result else { return };
                if pts.is_empty() {
                    return;
                }
                let pts = self.scale.apply(pts);
                let fit = deepslope::Fit::new(&pts, rect.width() as f64, rect.height() as f64, 24.0);
                let to_screen = |p: Point| {
                    let (x, y) = fit.apply(p);
                    egui::pos2(rect.left() + x as f32, rect.top() + y as f32)
                };
                let line: Vec<egui::Pos2> = pts.iter().map(|&p| to_screen(p)).collect();
                let blue = egui::Color32::from_rgb(0x1f, 0x6f, 0xeb);
                let painter = ui.painter_at(rect);
                painter.add(egui::Shape::line(line.clone(), egui::Stroke::new(1.5, blue)));
                if line.len() <= 200 {
                    for &p in &line[1..] {
                        painter.circle_filled(p, 2.5, blue);
                    }
                }
                painter.circle_filled(line[0], 5.0, egui::Color32::from_rgb(0xd1, 0x24, 0x2f));
            });
    }
}

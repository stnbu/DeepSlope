//! DeepSlope native viewer.
//!
//! Usage:
//!   deepslope 3 4 -2 5            numbers as arguments
//!   deepslope -f numbers.txt      numbers from a file (whitespace/comma separated)
//!   echo "3 4 -2 5" | deepslope - numbers from stdin
//!   deepslope --svg out.svg 3 4   write an SVG instead of opening a window
//!
//! In the window you can edit the numbers and the picture redraws.

use eframe::egui;
use std::io::Read;

const DEFAULT_NUMBERS: &str = "3 4 -2 5 1 -1 2";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    let svg_out = take_option(&mut args, "--svg")?;
    let file = take_option(&mut args, "-f")?;

    let text = if let Some(path) = file {
        std::fs::read_to_string(path)?
    } else if args.len() == 1 && args[0] == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        s
    } else if args.is_empty() {
        DEFAULT_NUMBERS.to_string()
    } else {
        args.join(" ")
    };

    if let Some(path) = svg_out {
        let numbers = deepslope::parse_numbers(&text)?;
        let pts = deepslope::points(&numbers)?;
        std::fs::write(&path, deepslope::to_svg(&pts, 800.0, 600.0))?;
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
        Box::new(move |_cc| Ok(Box::new(Viewer::new(text.trim().to_string())))),
    )?;
    Ok(())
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
    result: Result<Vec<deepslope::Point>, String>,
}

impl Viewer {
    fn new(text: String) -> Self {
        let mut v = Viewer { text, result: Ok(Vec::new()) };
        v.recompute();
        v
    }

    fn recompute(&mut self) {
        self.result = deepslope::parse_numbers(&self.text)
            .and_then(|n| deepslope::points(&n))
            .map_err(|e| e.to_string());
    }
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("input").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Numbers:");
                let edit = egui::TextEdit::singleline(&mut self.text)
                    .desired_width(f32::INFINITY)
                    .hint_text("e.g. 3 4 -2 5");
                if ui.add(edit).changed() {
                    self.recompute();
                }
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
                let fit = deepslope::Fit::new(pts, rect.width() as f64, rect.height() as f64, 24.0);
                let to_screen = |p: deepslope::Point| {
                    let (x, y) = fit.apply(p);
                    egui::pos2(rect.left() + x as f32, rect.top() + y as f32)
                };
                let line: Vec<egui::Pos2> = pts.iter().map(|&p| to_screen(p)).collect();
                let painter = ui.painter_at(rect);
                painter.add(egui::Shape::line(
                    line.clone(),
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(0x1f, 0x6f, 0xeb)),
                ));
                for &p in &line[1..] {
                    painter.circle_filled(p, 2.5, egui::Color32::from_rgb(0x1f, 0x6f, 0xeb));
                }
                painter.circle_filled(line[0], 5.0, egui::Color32::from_rgb(0xd1, 0x24, 0x2f));
            });
    }
}

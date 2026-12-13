//! `--range`: download many OEIS sequences and render each to an SVG file.
//!
//! Fetching and rendering run on separate thread pools joined by a channel:
//! `jobs` fetch threads take ids in increasing order and download them, and
//! one render thread per CPU core turns each sequence into `<dir>/A######.svg`.
//!
//! - Files that already exist are skipped, so an interrupted run can simply be
//!   started again. Files are written under a temporary name and renamed, so
//!   a half-written file never looks finished.
//! - With an open-ended range (`-`, or `<start>-`), the run stops once
//!   `END_GAP` ids in a row past the last sequence found don't exist.
//! - Network errors are retried a few times, with a growing pause, then
//!   reported and skipped. Sequences with no terms yet (newly "allocated"
//!   numbers) are skipped quietly and counted.

use crate::{fetch_oeis_with, FetchError};
use deepslope::{oeis, Figure, Style};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Ids past the last one found that may be missing before an open-ended run stops.
const END_GAP: u32 = 50;
/// Attempts per sequence before a network error is reported.
const ATTEMPTS: u32 = 3;
/// Print a progress line every this many rendered files.
const PROGRESS_EVERY: usize = 100;

/// Which ids to render. `end: None` means "until the sequences run out".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: u32,
    pub end: Option<u32>,
}

/// Parse `<start>-<end>` (ids like `A000045`, `A45` or `45`), `<start>-` for
/// "from start onwards", or `-` for "all, from A000001".
pub fn parse_range(text: &str) -> Result<Range, String> {
    let bad = || format!("--range needs <start>-<end>, e.g. A000001-A000100, or - for all; got {text:?}");
    if text.trim() == "-" {
        return Ok(Range { start: 1, end: None });
    }
    let (a, b) = text.split_once('-').ok_or_else(bad)?;
    let number = |s: &str| -> Result<u32, String> {
        oeis::normalize_id(s).map(|id| oeis::id_number(&id)).map_err(|e| e.to_string())
    };
    let start = number(a)?.max(1);
    let end = if b.trim().is_empty() { None } else { Some(number(b)?) };
    if end.is_some_and(|e| e < start) {
        return Err(format!("--range {text:?} ends before it starts"));
    }
    Ok(Range { start, end })
}

/// Check that `--svg` names an existing directory.
pub fn check_dir(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    match std::fs::metadata(&p) {
        Ok(m) if m.is_dir() => Ok(p),
        Ok(_) => Err(format!("--svg {path:?} is not a directory (with --range it must be one)")),
        Err(_) => Err(format!("--svg directory {path:?} does not exist")),
    }
}

#[derive(Default)]
struct Counts {
    rendered: AtomicUsize,
    skipped: AtomicUsize,
    not_found: AtomicUsize,
    no_terms: AtomicUsize,
    failed: AtomicUsize,
}

/// Run the batch. Returns an error only if nothing could be started.
pub fn run(range: Range, dir: &Path, count: usize, style: Style, jobs: usize) -> Result<(), String> {
    let started = Instant::now();
    let renderers = std::thread::available_parallelism().map_or(2, |n| n.get());
    match range.end {
        Some(end) => eprintln!(
            "rendering A{:06}..A{end:06} into {} ({jobs} download threads, {renderers} render threads)",
            range.start,
            dir.display()
        ),
        None => eprintln!(
            "rendering from A{:06} until the sequences run out, into {} ({jobs} download threads, {renderers} render threads)",
            range.start,
            dir.display()
        ),
    }

    let agent = ureq::Agent::new_with_defaults();
    let next = Arc::new(AtomicU32::new(range.start));
    // Highest id known to exist (fetched, or already on disk).
    let max_found = Arc::new(AtomicU32::new(range.start - 1));
    let counts = Arc::new(Counts::default());
    // Bounded, so downloads can't run far ahead of rendering.
    let (tx, rx) = mpsc::sync_channel::<(String, oeis::Sequence)>(jobs * 4);
    let rx = Arc::new(Mutex::new(rx));

    let fetchers: Vec<_> = (0..jobs)
        .map(|_| {
            let (agent, next, max_found, counts, tx) =
                (agent.clone(), next.clone(), max_found.clone(), counts.clone(), tx.clone());
            let dir = dir.to_path_buf();
            std::thread::spawn(move || loop {
                let n = next.fetch_add(1, Ordering::SeqCst);
                let past_end = match range.end {
                    Some(end) => n > end,
                    None => n > max_found.load(Ordering::SeqCst) + END_GAP,
                };
                if past_end || n > 999_999 {
                    break;
                }
                let id = oeis::id_from_number(n);
                if out_path(&dir, &id).exists() {
                    max_found.fetch_max(n, Ordering::SeqCst);
                    counts.skipped.fetch_add(1, Ordering::SeqCst);
                    continue;
                }
                match fetch_with_retries(&agent, &id) {
                    Ok(seq) => {
                        max_found.fetch_max(n, Ordering::SeqCst);
                        if tx.send((id, seq)).is_err() {
                            break;
                        }
                    }
                    Err(FetchError::NotFound(_)) => {
                        counts.not_found.fetch_add(1, Ordering::SeqCst);
                    }
                    Err(FetchError::NoTerms(_)) => {
                        max_found.fetch_max(n, Ordering::SeqCst);
                        counts.no_terms.fetch_add(1, Ordering::SeqCst);
                    }
                    Err(e) => {
                        // It probably exists; don't let it end an open-ended run.
                        max_found.fetch_max(n, Ordering::SeqCst);
                        counts.failed.fetch_add(1, Ordering::SeqCst);
                        eprintln!("{e}");
                    }
                }
            })
        })
        .collect();
    drop(tx); // the render threads finish once every fetcher has

    let render_threads: Vec<_> = (0..renderers)
        .map(|_| {
            let (rx, counts) = (rx.clone(), counts.clone());
            let dir = dir.to_path_buf();
            std::thread::spawn(move || loop {
                let msg = rx.lock().expect("render queue").recv();
                let Ok((id, seq)) = msg else { break };
                match render(&dir, &id, &seq, count, style) {
                    Ok(()) => {
                        let done = counts.rendered.fetch_add(1, Ordering::SeqCst) + 1;
                        if done % PROGRESS_EVERY == 0 {
                            eprintln!("{done} rendered (latest {id})");
                        }
                    }
                    Err(e) => {
                        counts.failed.fetch_add(1, Ordering::SeqCst);
                        eprintln!("{id}: {e}");
                    }
                }
            })
        })
        .collect();

    for t in fetchers.into_iter().chain(render_threads) {
        let _ = t.join();
    }
    let c = &counts;
    eprintln!(
        "done in {:.1?}: {} rendered, {} already there (skipped), {} with no terms yet, \
{} not found, {} failed",
        started.elapsed(),
        c.rendered.load(Ordering::SeqCst),
        c.skipped.load(Ordering::SeqCst),
        c.no_terms.load(Ordering::SeqCst),
        c.not_found.load(Ordering::SeqCst),
        c.failed.load(Ordering::SeqCst),
    );
    Ok(())
}

fn out_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.svg"))
}

fn fetch_with_retries(agent: &ureq::Agent, id: &str) -> Result<oeis::Sequence, FetchError> {
    let mut attempt = 1;
    loop {
        match fetch_oeis_with(agent, id) {
            Err(FetchError::Other(_)) if attempt < ATTEMPTS => {
                std::thread::sleep(Duration::from_secs(2u64.pow(attempt)));
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn render(dir: &Path, id: &str, seq: &oeis::Sequence, count: usize, style: Style) -> Result<(), String> {
    let numbers: Vec<f64> = seq.numbers.iter().copied().take(count).collect();
    let figure = Figure::new(&numbers).map_err(|e| e.to_string())?;
    let caption = match &seq.name {
        Some(name) => format!("{id}: {name}"),
        None => id.to_string(),
    };
    let svg = deepslope::to_svg_styled(&figure, 800.0, 600.0, Some(&caption), style);
    let path = out_path(dir, id);
    let tmp = path.with_extension("svg.part");
    std::fs::write(&tmp, svg).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("could not write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("A000001-A000100").unwrap(), Range { start: 1, end: Some(100) });
        assert_eq!(parse_range("45-A50").unwrap(), Range { start: 45, end: Some(50) });
        assert_eq!(parse_range("-").unwrap(), Range { start: 1, end: None });
        assert_eq!(parse_range("A300000-").unwrap(), Range { start: 300000, end: None });
        assert_eq!(parse_range("0-3").unwrap(), Range { start: 1, end: Some(3) });
        assert!(parse_range("10-5").is_err());
        assert!(parse_range("A45").is_err());
        assert!(parse_range("x-y").is_err());
    }
}

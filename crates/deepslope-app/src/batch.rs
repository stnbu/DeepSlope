//! `--oeisids`: download many OEIS sequences and render each to an SVG file.
//!
//! Fetching and rendering run on separate thread pools joined by a channel:
//! `jobs` fetch threads take ids in the order listed and download them, and
//! one render thread per CPU core turns each sequence into `<dir>/A######.svg`.
//!
//! - Files that already exist are skipped, so an interrupted run can simply be
//!   started again. Files are written under a temporary name and renamed, so
//!   a half-written file never looks finished.
//! - In an open-ended range (`-`, or `<start>-`), the run moves on once
//!   `END_GAP` ids in a row past the last sequence found don't exist.
//! - Network errors are retried a few times, with a growing pause, then
//!   reported and skipped. Sequences with no terms yet (newly "allocated"
//!   numbers) are skipped quietly and counted.
//! - "429 Too Many Requests" from OEIS pauses every download thread (for as
//!   long as OEIS's `Retry-After` says, or a growing wait if it doesn't say),
//!   then spaces requests further apart; see `Pacer`.

use crate::{fetch_oeis_with, new_agent, FetchError};
use deepslope::{oeis, Figure, Style};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Ids past the last one found that may be missing before an open-ended run stops.
const END_GAP: u32 = 50;
/// Attempts per sequence before a network error is reported.
const ATTEMPTS: u32 = 3;
/// Attempts per sequence while OEIS keeps answering 429.
const RATE_LIMITED_ATTEMPTS: u32 = 10;
/// Pause after a 429 without a `Retry-After`, doubling on each 429 in a row.
const FIRST_PAUSE: Duration = Duration::from_secs(15);
const LONGEST_PAUSE: Duration = Duration::from_secs(300);
/// Gap between requests once OEIS has asked us to slow down: it starts here,
/// doubles on each 429 (up to the max), and shrinks slowly while all is well.
const FIRST_SPACING: Duration = Duration::from_millis(250);
const LONGEST_SPACING: Duration = Duration::from_secs(5);

/// Shared by all download threads, so a 429 slows all of them down at once.
struct Pacer {
    state: Mutex<PacerState>,
}

struct PacerState {
    /// No request starts before this (set by a 429).
    resume_at: Instant,
    /// The earliest the next request may start (request spacing).
    next_slot: Instant,
    /// Minimum gap between request starts; zero until the first 429.
    spacing: Duration,
    /// Pause for the next 429 that has no `Retry-After`.
    pause: Duration,
}

impl Pacer {
    fn new() -> Self {
        let now = Instant::now();
        Pacer {
            state: Mutex::new(PacerState {
                resume_at: now,
                next_slot: now,
                spacing: Duration::ZERO,
                pause: FIRST_PAUSE,
            }),
        }
    }

    /// Wait for this thread's turn to send a request.
    fn wait_turn(&self) {
        let start = {
            let mut s = self.state.lock().expect("pacer");
            let start = Instant::now().max(s.resume_at).max(s.next_slot);
            s.next_slot = start + s.spacing;
            start
        };
        let now = Instant::now();
        if start > now {
            std::thread::sleep(start - now);
        }
    }

    /// OEIS said 429: pause everyone and space requests further apart.
    fn rate_limited(&self, retry_after: Option<Duration>) {
        let mut s = self.state.lock().expect("pacer");
        let wait = retry_after.unwrap_or(s.pause);
        let until = Instant::now() + wait;
        if until > s.resume_at {
            s.resume_at = until;
            s.pause = (s.pause * 2).min(LONGEST_PAUSE);
            s.spacing = if s.spacing.is_zero() { FIRST_SPACING } else { (s.spacing * 2).min(LONGEST_SPACING) };
            eprintln!(
                "OEIS says too many requests (429): pausing all downloads for {}s, \
then one request every {:.2}s at most",
                wait.as_secs(),
                s.spacing.as_secs_f64()
            );
        }
    }

    /// A request went through: ease off the extra spacing a little.
    fn succeeded(&self) {
        let mut s = self.state.lock().expect("pacer");
        s.pause = FIRST_PAUSE;
        s.spacing = s.spacing.mul_f64(0.98);
    }
}
/// Print a progress line every this many rendered files.
const PROGRESS_EVERY: usize = 100;

/// One item of an `--oeisids` list: a single id has `start == end`, and
/// `end: None` means "until the sequences run out".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: u32,
    pub end: Option<u32>,
}

/// Parse an `--oeisids` list: comma-separated items, each a single id
/// (`A000045`, `A45` or `45`), a range `<start>-<end>` (inclusive),
/// `<start>-` for "from start to the last sequence", or `-` for all.
/// For example `A000045,A000108,A002487-A002490`.
pub fn parse_ids(text: &str) -> Result<Vec<Range>, String> {
    let items: Vec<&str> = text.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
    if items.is_empty() {
        return Err("--oeisids needs ids, e.g. A000045,A000108,A002487-A002490, or - for all".into());
    }
    items.into_iter().map(parse_item).collect()
}

fn parse_item(item: &str) -> Result<Range, String> {
    if item == "-" {
        return Ok(Range { start: 1, end: None });
    }
    let number = |s: &str| -> Result<u32, String> {
        oeis::normalize_id(s)
            .map(|id| oeis::id_number(&id).max(1))
            .map_err(|e| format!("--oeisids: {e}"))
    };
    let Some((a, b)) = item.split_once('-') else {
        let n = number(item)?;
        return Ok(Range { start: n, end: Some(n) });
    };
    let start = number(a)?;
    let end = if b.trim().is_empty() { None } else { Some(number(b)?) };
    if end.is_some_and(|e| e < start) {
        return Err(format!("--oeisids: {item:?} ends before it starts"));
    }
    Ok(Range { start, end })
}

/// Hands out ids to the download threads, item by item in the order given.
struct Cursor {
    ranges: Vec<Range>,
    item: usize,
    /// Next id within the current item; 0 = not started it yet.
    next: u32,
}

impl Cursor {
    /// The next id to fetch, or `None` when the list is done. `max_found`
    /// (highest id known to exist) decides where an open-ended item ends.
    fn next_id(&mut self, max_found: &AtomicU32) -> Option<u32> {
        loop {
            let r = *self.ranges.get(self.item)?;
            if self.next < r.start {
                self.next = r.start;
                max_found.fetch_max(r.start - 1, Ordering::SeqCst);
            }
            let n = self.next;
            let done = n > 999_999
                || match r.end {
                    Some(end) => n > end,
                    None => n > max_found.load(Ordering::SeqCst) + END_GAP,
                };
            if done {
                self.item += 1;
                self.next = 0;
                continue;
            }
            self.next += 1;
            return Some(n);
        }
    }
}

/// Check that `--svg` names an existing directory.
pub fn check_dir(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    match std::fs::metadata(&p) {
        Ok(m) if m.is_dir() => Ok(p),
        Ok(_) => Err(format!("--svg {path:?} is not a directory (with --oeisids it must be one)")),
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
pub fn run(ranges: Vec<Range>, dir: &Path, count: usize, style: Style, jobs: usize) -> Result<(), String> {
    let started = Instant::now();
    let renderers = std::thread::available_parallelism().map_or(2, |n| n.get());
    eprintln!(
        "rendering {} into {} ({jobs} download threads, {renderers} render threads)",
        describe(&ranges),
        dir.display()
    );

    let agent = new_agent();
    let pacer = Arc::new(Pacer::new());
    let cursor = Arc::new(Mutex::new(Cursor { ranges, item: 0, next: 0 }));
    // Highest id known to exist (fetched, or already on disk).
    let max_found = Arc::new(AtomicU32::new(0));
    let counts = Arc::new(Counts::default());
    // Bounded, so downloads can't run far ahead of rendering.
    let (tx, rx) = mpsc::sync_channel::<(String, oeis::Sequence)>(jobs * 4);
    let rx = Arc::new(Mutex::new(rx));

    let fetchers: Vec<_> = (0..jobs)
        .map(|_| {
            let (agent, cursor, max_found, counts, tx) =
                (agent.clone(), cursor.clone(), max_found.clone(), counts.clone(), tx.clone());
            let pacer = pacer.clone();
            let dir = dir.to_path_buf();
            std::thread::spawn(move || loop {
                let next = cursor.lock().expect("cursor").next_id(&max_found);
                let Some(n) = next else { break };
                let id = oeis::id_from_number(n);
                if out_path(&dir, &id).exists() {
                    max_found.fetch_max(n, Ordering::SeqCst);
                    counts.skipped.fetch_add(1, Ordering::SeqCst);
                    continue;
                }
                match fetch_with_retries(&agent, &pacer, &id) {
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

/// "A000045, A000108-A000110 and A400000 onwards" for the start-up line.
fn describe(ranges: &[Range]) -> String {
    let parts: Vec<String> = ranges
        .iter()
        .map(|r| match r.end {
            Some(e) if e == r.start => format!("A{e:06}"),
            Some(e) => format!("A{:06}-A{e:06}", r.start),
            None if r.start == 1 => "all sequences".to_string(),
            None => format!("A{:06} onwards", r.start),
        })
        .collect();
    match parts.len() {
        0..=6 => parts.join(", "),
        n => format!("{} … ({n} items)", parts[..5].join(", ")),
    }
}

fn out_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.svg"))
}

fn fetch_with_retries(agent: &ureq::Agent, pacer: &Pacer, id: &str) -> Result<oeis::Sequence, FetchError> {
    let (mut attempt, mut limited) = (1, 1);
    loop {
        pacer.wait_turn();
        match fetch_oeis_with(agent, id) {
            Err(FetchError::RateLimited(wait)) if limited < RATE_LIMITED_ATTEMPTS => {
                pacer.rate_limited(wait);
                limited += 1;
            }
            Err(FetchError::Other(_)) if attempt < ATTEMPTS => {
                std::thread::sleep(Duration::from_secs(2u64.pow(attempt)));
                attempt += 1;
            }
            Ok(seq) => {
                pacer.succeeded();
                return Ok(seq);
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
    fn pacer_pauses_everyone_then_spaces_requests() {
        let pacer = Pacer::new();
        let t = Instant::now();
        pacer.wait_turn();
        assert!(t.elapsed() < Duration::from_millis(50), "no wait before any 429");
        pacer.rate_limited(Some(Duration::from_millis(300)));
        let t = Instant::now();
        pacer.wait_turn(); // waits out the pause
        pacer.wait_turn(); // then waits one spacing gap
        let took = t.elapsed();
        assert!(took >= Duration::from_millis(300) + FIRST_SPACING, "{took:?}");
        assert!(took < Duration::from_millis(900), "{took:?}");
    }

    #[test]
    fn id_lists() {
        let r = |start, end| Range { start, end };
        assert_eq!(parse_ids("A000001-A000100").unwrap(), [r(1, Some(100))]);
        assert_eq!(parse_ids("45-A50").unwrap(), [r(45, Some(50))]);
        assert_eq!(parse_ids("-").unwrap(), [r(1, None)]);
        assert_eq!(parse_ids("A300000-").unwrap(), [r(300000, None)]);
        assert_eq!(parse_ids("A45").unwrap(), [r(45, Some(45))]);
        assert_eq!(
            parse_ids("A1, 3,a7-A9,").unwrap(),
            [r(1, Some(1)), r(3, Some(3)), r(7, Some(9))]
        );
        assert!(parse_ids("10-5").is_err());
        assert!(parse_ids("x-y").is_err());
        assert!(parse_ids(" , ").is_err());
        assert!(parse_ids("1,B2").is_err());
    }

    #[test]
    fn cursor_walks_items_in_order() {
        let ranges = parse_ids("7,3-4,A1").unwrap();
        let mut c = Cursor { ranges, item: 0, next: 0 };
        let found = AtomicU32::new(0);
        let ids: Vec<u32> = std::iter::from_fn(|| c.next_id(&found)).collect();
        assert_eq!(ids, [7, 3, 4, 1]);
    }

    #[test]
    fn cursor_open_range_stops_past_last_found() {
        let mut c = Cursor { ranges: parse_ids("10-,2").unwrap(), item: 0, next: 0 };
        let found = AtomicU32::new(0);
        let mut ids = Vec::new();
        while let Some(n) = c.next_id(&found) {
            if n <= 12 {
                found.fetch_max(n, Ordering::SeqCst); // pretend 10..=12 exist
            }
            ids.push(n);
        }
        // 10..=12, then END_GAP misses, then the next item.
        assert_eq!(ids.len(), 3 + END_GAP as usize + 1);
        assert_eq!(*ids.last().unwrap(), 2);
    }
}

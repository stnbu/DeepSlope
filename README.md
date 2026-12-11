# DeepSlope

Draws a "relative slope" polyline from a list of nonzero numbers.

- Segment 0 has length `n0` along +x.
- Segment `i >= 1` has length `|ni|` and turns by `atan(ni / n(i-1))` relative
  to the previous segment, so every turn is strictly within ±90°. A negative
  ratio turns clockwise.

## Layout

- `crates/deepslope`: core library (numbers → points, fit-to-box, SVG). No
  dependencies; builds for `wasm32-unknown-unknown` as is.
- `crates/deepslope-app`: native viewer built on eframe/egui (which also targets
  the web, for the later WASM version).

## Run

    cargo run --release                          # demo: first 1000 Fibonacci numbers
    cargo run --release -- fib 30                # first 30 Fibonacci numbers
    cargo run --release -- --list primes         # built-in list: fibonacci or primes
    cargo run --release -- --list primes --count 50   # first 50 primes (default 1000)
    cargo run --release -- --oeis A000108        # a sequence from oeis.org (b-file)
    cargo run --release -- --scale linear        # true proportions instead of log
    cargo run --release -- 3 4 -2 5 1 -1 2      # your own numbers
    cargo run --release -- -f numbers.txt        # numbers from a file
    echo "1 1 1 1 1 1 1 1" | cargo run -- -      # from stdin (an octagon)
    cargo run -- --svg out.svg 3 4 -2 5          # write an SVG, no window

Scales: `log` (default) keeps each corner's angle around the origin but uses
`ln(1 + distance)`, so fast-growing sequences stay visible end to end; `linear`
shows true proportions, where the early part of a growing sequence shrinks to a dot.

OEIS sequences come from their b-file (thousands of terms). Zero terms are
skipped, and the sequence stops before the first term too large for `f64`; the
window shows when either happens. The sequence's short description
(its OEIS "name") is shown above the picture in the window and the SVG. In the window, type `oeis A000040` and press
Enter to fetch another sequence. Parsing lives in `crates/deepslope/src/oeis.rs`
so the web version can share it (its b-file redirect has no CORS headers, though).

Numbers may be separated by spaces, newlines or commas. In the window you can
edit the list and the picture redraws.

    cargo test -p deepslope

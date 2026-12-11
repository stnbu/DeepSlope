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

    cargo run --release -- 3 4 -2 5 1 -1 2      # open a window
    cargo run --release -- -f numbers.txt        # numbers from a file
    echo "1 1 1 1 1 1 1 1" | cargo run -- -      # from stdin (an octagon)
    cargo run -- --svg out.svg 3 4 -2 5          # write an SVG, no window

Numbers may be separated by spaces, newlines or commas. In the window you can
edit the list and the picture redraws.

    cargo test -p deepslope

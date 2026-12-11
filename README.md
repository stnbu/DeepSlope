# DeepSlope

DeepSlope turns a list of numbers into a picture. Each number becomes one line
segment, and each segment's direction depends on the number before it. Simple
sequences give simple shapes, and famous ones give spirals, rosettes and odd
fractal-looking trails.

![Stern's diatomic sequence (OEIS A002487)](docs/A002487.svg)

## The rule

Given nonzero numbers `n0, n1, n2, …`:

1. Start at the origin and draw `n0` along the positive x axis.
2. For each next number `ni`, treat the previous number as the **run** and
   `ni` as the **rise**. Turn by the angle of that slope, `atan(ni / n(i-1))`,
   **relative to the segment you just drew**, then draw a segment of length `ni`.
3. Repeat to the end of the list.

Some consequences:

- Every turn is strictly between −90° and +90°. Equal neighbours turn 45°, so
  eight `1`s close into an octagon.
- A negative ratio turns clockwise; a positive one counter-clockwise.
- A negative number has a negative length: its segment is drawn backwards
  (turned around 180°) from the heading.
- Zero is not allowed (a zero run has no slope).

The picture is static and scaled to fit; there is no animation.

### Changing the rules

The two rules about negative numbers each live in one small function in
[`crates/deepslope/src/lib.rs`](crates/deepslope/src/lib.rs), marked
`BEHAVIOUR KNOB`:

| Function | Now | Alternative |
| --- | --- | --- |
| `turn(run, rise)` | `atan(rise / run)`: turns stay within ±90° | `rise.atan2(run)`: a negative run points backwards, turns up to ±180° |
| `segment_length(n)` | `n`: negative numbers draw backwards | `n.abs()`: every segment draws forwards |

Only the drawn segment is reversed; the next turn is measured from the
unreversed heading. The comment on `segment_length` explains how to make the
reversal carry forward instead.

## Install

You need Rust (via [rustup](https://rustup.rs)). Then, from this folder:

```bash
cargo run --release
```

That opens a window showing the first 1000 Fibonacci numbers. To install the
`deepslope` command on your path:

```bash
cargo install --path crates/deepslope-app
```

## Usage

```bash
deepslope                          # first 1000 Fibonacci numbers (works offline)
deepslope 3 4 -2 5 1 -1 2          # your own numbers
deepslope fib 30                   # the first 30 Fibonacci numbers
deepslope --oeis A005132           # a sequence from the OEIS (first 1000 terms)
deepslope --oeis 40 --count 5000   # the first 5000 primes
deepslope -f numbers.txt           # numbers from a file
echo "1 1 1 1 1 1 1 1" | deepslope -   # numbers from standard input
deepslope --svg out.svg --oeis A002487  # save an SVG instead of opening a window
deepslope --help
```

Numbers can be separated by spaces, commas or newlines, and may be decimals.
With `cargo run`, put `--` before the arguments: `cargo run --release -- --oeis A000045`.

| Option | Meaning |
| --- | --- |
| `--oeis ID` | Fetch a sequence from [oeis.org](https://oeis.org). Accepts `A000045`, `A45` or `45`. |
| `--count N` | How many terms of `--oeis` to draw. Default 1000. |
| `--scale log\|linear` | How to fit the picture (see below). Default `log`. |
| `--svg FILE` | Write an SVG file and exit, without opening a window. |
| `-f FILE` | Read numbers from a file. |
| `-` | Read numbers from standard input. |

### The window

- The input box at the top accepts anything you could pass on the command
  line: a list of numbers, `fib N`, or `oeis ID [N]`. The picture redraws as
  you type. For `oeis`, press **Enter** to fetch the sequence.
- **Log / Linear** switches the scale.
- The red dot marks the start. For OEIS sequences, the sequence's short
  description is shown above the picture.

### Scales

Some sequences grow so fast that, drawn to true proportions, the last few
segments fill the window and everything before them shrinks to a dot.

- **Log** (default) keeps each corner's direction from the start point, but
  replaces its distance `r` with `ln(1 + r)`. Everything is visible, at the
  cost of true lengths and angles.
- **Linear** draws true proportions. It works well for slow-growing sequences
  such as the primes.

## OEIS sequences

`--oeis` downloads the sequence's b-file, which usually has thousands of terms,
plus its short description. Because the rule needs nonzero, drawable numbers:

- **Zeros are skipped.** Many sequences start with 0, such as Fibonacci (A000045).
- **Huge terms end the sequence.** Drawing stops before the first term larger
  than about 10³⁰⁸ (the limit of a 64-bit float). The Catalan numbers
  (A000108), for example, stop after 520 terms.

The status line under the input box says when either happens.

Some sequences worth trying:

| ID | Sequence | What to expect |
| --- | --- | --- |
| A002487 | Stern's diatomic | Nested loops trailing off to one side |
| A005132 | Recamán's | Wild swings |
| A000040 | Primes | A slowly growing near-octagon |
| A000045 | Fibonacci | A fast spiral (try both scales) |
| A000108 | Catalan numbers | A dense rosette |
| A033999 | 1, −1, 1, −1, … | A check of the negative-number rules |

## Project layout

```
crates/deepslope/        core library: numbers → points, scaling, SVG, OEIS parsing
  src/lib.rs             the rule, scales, fit-to-box, SVG output
  src/oeis.rs            OEIS ids, URLs, b-file and description parsing
crates/deepslope-app/    the `deepslope` program: command line + window (egui)
docs/                    images for this README
```

The core library has no dependencies and already compiles for WebAssembly
(`cargo build -p deepslope --target wasm32-unknown-unknown`). The window is
built with [egui](https://github.com/emilk/egui), which also runs in browsers.
Both are meant to carry over to a web version.

## Tests

```bash
cargo test
```

The tests cover the rule (including the negative-number and 45° cases), input
parsing, fitting to the window, 1000 Fibonacci terms, and OEIS parsing.

## Notes for a web version

- The core library and `oeis.rs` can be used unchanged; only fetching differs.
- Browsers can't read OEIS b-files directly from another site: the b-file link
  redirects to storage that doesn't send CORS headers. The JSON record
  (`oeis::json_url`) does allow it, but only holds about 40 terms. A web version
  needs either a small proxy or to accept short sequences.

# DeepSlope

DeepSlope turns a list of numbers into a picture. Each number becomes one line
segment, and each segment's direction depends on the number before it. Simple
sequences give simple shapes, and famous ones give spirals, rosettes and odd
fractal-looking trails.

![Stern's diatomic sequence (OEIS A002487)](docs/A002487.svg)

## The rule

Given numbers `n0, n1, n2, …`:

1. Start at the origin and draw `n0` along the positive x axis.
2. For each next number `ni`, treat the previous number as the **run** and
   `ni` as the **rise**. Turn by the angle of that slope, `atan(ni / n(i-1))`,
   **relative to the segment you just drew**, then draw a segment of length `ni`.
3. A **zero** draws a circle centred where the path has got to, with radius
   equal to the previous number (its size, if negative). Then the path goes
   back to the origin, and the next number starts afresh along the positive
   x axis, just like `n0`.
4. Repeat to the end of the list.

Some consequences:

- Every turn is strictly between −90° and +90°. Equal neighbours turn 45°, so
  eight `1`s close into an octagon.
- A negative ratio turns clockwise; a positive one counter-clockwise.
- A negative number has a negative length: its segment is drawn backwards
  (turned around 180°) from the heading.
- A zero first in the list, or straight after another zero, has no previous
  number to size its circle, so it draws nothing and only restarts the path.
- Filled triangles (`--fill`) never bridge a zero.

The picture is static and drawn to true proportions, scaled to fit; there is
no animation.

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
deepslope --ec                     # y values from a toy elliptic curve
deepslope -f numbers.txt           # numbers from a file
echo "1 1 1 1 1 1 1 1" | deepslope -   # numbers from standard input
deepslope --oeis A002487 --color --fill  # colour gradient and filled triangles
deepslope --svg out.svg --oeis A002487  # save an SVG instead of opening a window
deepslope --help
```

Numbers can be separated by spaces, commas or newlines, and may be decimals.
With `cargo run`, put `--` before the arguments: `cargo run --release -- --oeis A000045`.

| Option | Meaning |
| --- | --- |
| `--oeis ID` | Fetch a sequence from [oeis.org](https://oeis.org). Accepts `A000045`, `A45` or `45`. |
| `--ec` | Use y values from the toy elliptic curve (see below). |
| `--count N` | How many terms of `--oeis` or `--ec` to draw. Default 1000. |
| `--color` | Colour the path from blue (first segment) to red (last). See below. |
| `--fill` | Fill the triangle made by each pair of neighbouring segments, and each zero's circle. See below. |
| `--svg FILE` | Write an SVG file and exit, without opening a window. |
| `-f FILE` | Read numbers from a file. |
| `-` | Read numbers from standard input. |

### The window

- The input box at the top accepts anything you could pass on the command
  line: a list of numbers, `fib N`, `ec [N]`, or `oeis ID [N]`. The picture redraws as
  you type. For `oeis`, press **Enter** to fetch the sequence.
- The **Color** and **Fill** checkboxes turn those on and off.
- The black dot marks the start. For OEIS sequences, the sequence's short
  description is shown above the picture.

### Colour and triangles

`--color` colours each segment (and triangle and circle) by its position in the
list. The first number is always blue and the last always red, whatever `--count` is, with the colour
moving smoothly between them through cyan, green, yellow and orange. That makes
early and late parts of the path easy to tell apart, even where they overlap.

The gradient sweeps two thirds of the way round the colour wheel, so its ends
don't meet. It is computed in OKLCH, a colour space where equal steps look
equally different, so no stretch of the path gets an unfairly large or small
share of the change. The code is `gradient` in
[`crates/deepslope/src/lib.rs`](crates/deepslope/src/lib.rs).

`--fill` fills a triangle at every step: the start of segment n, the corner
where segments n and n+1 meet, and the end of segment n+1. The triangles are
see-through (30% opaque) because they overlap heavily, and the lines are drawn
on top. Each zero's circle is filled the same way. With `--color`, each
triangle or circle takes the colour of its position; without it, they are a
pale blue.

![Stern's diatomic sequence with --color --fill](docs/A002487-color-fill.svg)

Zeros make separate figures that all start at the origin. The digits of pi
(A000796) have plenty:

![Digits of pi with --color --fill](docs/A000796-zeros.svg)

## OEIS sequences

`--oeis` downloads the sequence's b-file, which usually has thousands of terms,
plus its short description.

- **Zeros are kept,** and draw circles and restart the path as usual. Many
  sequences start with 0, such as Fibonacci (A000045); that first zero just
  restarts at the origin, so it changes nothing.
- **Huge terms end the sequence.** Drawing stops before the first term larger
  than about 10³⁰⁸ (the limit of a 64-bit float). The Catalan numbers
  (A000108), for example, stop after 520 terms.

The status line under the input box says when a sequence runs short, and how
many circles were drawn.

Some sequences worth trying:

| ID | Sequence | What to expect |
| --- | --- | --- |
| A002487 | Stern's diatomic | Nested loops trailing off to one side |
| A005132 | Recamán's | Wild swings |
| A000040 | Primes | A slowly growing near-octagon |
| A000045 | Fibonacci | A fast spiral; the last few segments fill the frame |
| A000796 | Digits of pi | Many restarts and circles |
| A008683 | Möbius function | Short ±1 paths and lots of circles |
| A033999 | 1, −1, 1, −1, … | A check of the negative-number rules |

## Toy elliptic curve (`--ec`)

`--ec` makes its numbers the way elliptic-curve cryptography does, just with
tiny values. The curve is

    y² = x³ + 7  (mod 1051)

which is the equation of Bitcoin's curve (secp256k1) with a 4-digit prime in
place of a 78-digit one. Starting from the point G = (3, 385), it adds G over
and over to get G, 2G, 3G, …, and keeps each point's **y** as the next number.

Each addition is the textbook "chord and tangent" rule, all done mod 1051:

1. **Slope.** Take the line through the two points. When adding a point to
   itself (2G), use the tangent there, whose slope is (3x² + a) / 2y.
2. **Intersection.** That line meets the curve at exactly one more point, with
   x₃ = slope² − x₁ − x₂.
3. **Flip.** Reflect that point over the x axis (negate y). The result is the sum.

Division mod a prime means multiplying by an inverse. The code is in
[`crates/deepslope/src/ec.rs`](crates/deepslope/src/ec.rs), with comments for
each step.

Why this curve:

- **It has 1093 points**, including the "point at infinity", and 1093 is prime.
  So the group is cyclic, and G visits every point before coming back. The
  default 1000 terms never repeat.
- **No zeros.** y = 0 never happens: such a point would have
  order 2, and 2 doesn't divide 1093. The point at infinity (1093·G) has no y,
  so it is skipped. With `--count` above 1092 the pattern simply starts over.
- **Hidden symmetry.** kG and (1093 − k)G are mirror images: same x, and y
  values that add up to 1051. So the second half of the cycle replays the
  first half backwards, with each y replaced by 1051 − y.

The result looks like a random walk of loops, which is the point: those values
are meant to look unpredictable.

![Toy elliptic curve](docs/ec.svg)

## Project layout

```
crates/deepslope/        core library: numbers → points, scaling, SVG, OEIS, toy curve
  src/lib.rs             the rule (incl. zeros), colours, fit-to-box, SVG output
  src/oeis.rs            OEIS ids, URLs, b-file and description parsing
  src/ec.rs              the toy elliptic curve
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

The tests cover the rule (including the negative-number, 45° and zero cases), input
parsing, fitting to the window, 1000 Fibonacci terms, OEIS parsing, and the
elliptic curve (every point is on the curve, 2G is right, the group has 1093 points).

## Notes for a web version

- The core library and `oeis.rs` can be used unchanged; only fetching differs.
- Browsers can't read OEIS b-files directly from another site: the b-file link
  redirects to storage that doesn't send CORS headers. The JSON record
  (`oeis::json_url`) does allow it, but only holds about 40 terms. A web version
  needs either a small proxy or to accept short sequences.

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
3. A **zero** draws a small dot (6 pixels across, whatever the zoom) where the
   path has got to. The next number then starts from that same point,
   heading along the positive x axis as if it were `n0`: its turn ignores
   the segment before the zero.
4. Repeat to the end of the list.

Some consequences:

- Every turn is strictly between −90° and +90°. Equal neighbours turn 45°, so
  eight `1`s close into an octagon.
- A negative ratio turns clockwise; a positive one counter-clockwise.
- A negative number has a negative length: its segment is drawn backwards
  (turned around 180°) from the heading.
- A zero first in the list puts its dot on the start mark. A zero straight
  after another zero dots the same spot again.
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
deepslope --oeisid A005132           # a sequence from the OEIS (first 1000 terms)
deepslope --oeisid 40 --count 5000   # the first 5000 primes
deepslope --ec                     # y values from a toy elliptic curve
deepslope -f numbers.txt           # numbers from a file
echo "1 1 1 1 1 1 1 1" | deepslope -   # numbers from standard input
deepslope --oeisid A002487 --color --fill  # colour gradient and filled triangles
deepslope --svg out.svg --oeisid A002487  # save an SVG instead of opening a window
deepslope --oeisids A45,A108,A2487-A2490 --svg pictures/   # batch: one SVG per sequence
deepslope --help
```

Numbers can be separated by spaces, commas or newlines, and may be decimals.
With `cargo run`, put `--` before the arguments: `cargo run --release -- --oeisid A000045`.

| Option | Meaning |
| --- | --- |
| `--oeisid ID` | Fetch a sequence from [oeis.org](https://oeis.org). Accepts `A000045`, `A45` or `45`. |
| `--ec` | Use y values from the toy elliptic curve (see below). |
| `--count N` | How many terms of `--oeisid` or `--ec` to draw. Default 1000. |
| `--color` | Colour the path from blue (first segment) to red (last). See below. |
| `--fill` | Fill the triangle made by each pair of neighbouring segments. See below. |
| `--svg FILE` | Write an SVG file and exit, without opening a window. |
| `-f FILE` | Read numbers from a file. |
| `-` | Read numbers from standard input. |
| `--oeisids LIST` | Batch-render a list of OEIS sequences into a directory (see below). |
| `--jobs N` | Download threads for `--oeisids`. Default 4. |

### The window

- The input box at the top accepts anything you could pass on the command
  line: a list of numbers, `fib N`, `ec [N]`, or `oeis ID [N]`. The picture redraws as
  you type. For `oeis`, press **Enter** to fetch the sequence.
- The **Color** and **Fill** checkboxes turn those on and off.
- The black dot marks the start. For OEIS sequences, the sequence's short
  description is shown above the picture.

### Colour and triangles

`--color` colours each segment (and triangle and zero dot) by its position in the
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
on top. With `--color`, each triangle takes the colour of its position;
without it, they are a pale blue.

![Stern's diatomic sequence with --color --fill](docs/A002487-color-fill.svg)

Each zero straightens the path out along +x and starts a new figure where
the last one ended. The digits of pi (A000796) have plenty of zeros:

![Digits of pi with --color --fill](docs/A000796-zeros.svg)

## OEIS sequences

`--oeisid` downloads the sequence's b-file, which usually has thousands of terms,
plus its short description.

- **Zeros are kept,** and draw dots as usual. Many sequences start with 0,
  such as Fibonacci (A000045); that first zero only puts a dot on the start
  mark.
- **Huge terms end the sequence.** Drawing stops before the first term larger
  than about 10³⁰⁸ (the limit of a 64-bit float). The Catalan numbers
  (A000108), for example, stop after 520 terms.

The status line under the input box says when a sequence runs short, and how
many zeros there were.

Some sequences worth trying:

| ID | Sequence | What to expect |
| --- | --- | --- |
| A002487 | Stern's diatomic | Nested loops trailing off to one side |
| A005132 | Recamán's | Wild swings |
| A000040 | Primes | A slowly growing near-octagon |
| A000045 | Fibonacci | A fast spiral; the last few segments fill the frame |
| A000796 | Digits of pi | Many fresh starts along +x |
| A008683 | Möbius function | Short ±1 paths on a grid, often reset to +x |
| A033999 | 1, −1, 1, −1, … | A check of the negative-number rules |

### Batch rendering (`--oeisids`)

`--oeisids` downloads a list of OEIS sequences and writes one SVG per sequence,
named after its id (`A000045.svg`), into the directory given with `--svg`. The
directory must already exist.

```bash
mkdir pictures
deepslope --oeisids A000045,A000108,A002487 --svg pictures/      # three sequences
deepslope --oeisids A1-A100,A2487,A5132-A5140 --svg pictures/    # ids and ranges mixed
deepslope --oeisids A350000- --svg pictures/ --color --fill      # from A350000 to the end
deepslope --oeisids - --svg pictures/ --jobs 8                   # all of them
```

- **The list** is comma-separated. Each item is one id, an inclusive range
  `START-END`, `START-` (from START to the last sequence), or `-` (all, from
  A000001). Ids can be written `A000045`, `A45` or `45`. Items are worked
  through in the order given.
- **The end.** An open-ended item stops after 50 ids in a row past the last
  sequence found don't exist, and the run moves on to the next item.
- **Other options:** `--count`, `--color` and `--fill` apply to every picture.
- **Threads.** `--jobs` download threads (default 4) fetch sequences in
  list order, and one render thread per CPU core draws and writes them.
  Downloading is the slow part, so `--jobs` sets the speed. Please keep it
  modest: OEIS is a free, volunteer-run service.
- **Resuming.** Pictures already in the directory are skipped, so a stopped
  run can just be started again. Files are written under a temporary name
  and renamed when complete.
- **Problems** are reported and skipped: network errors (after 3 tries),
  and sequences with no terms yet (newly "allocated" numbers, counted in the
  summary).
- **"429 Too Many Requests".** When OEIS says this, every download thread
  pauses together: for as long as OEIS's `Retry-After` header asks, or else
  15 seconds, doubling on each 429 in a row (up to 5 minutes). Afterwards
  requests are spaced out (from 0.25 seconds apart, doubling with each further
  429, up to 5 seconds), and the spacing eases off slowly while requests keep
  succeeding. A sequence is only reported as failed after 10 429s in a row.

Progress is printed every 100 pictures, with a summary at the end.

For scale: on one test, 30 sequences took about 5 seconds with 4 download
threads, and each picture with `--color --fill` is about 100 KB. The whole
OEIS (about 400,000 sequences) would take many hours and around 40 GB.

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
  src/batch.rs           --oeisids: parallel download and rendering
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

One test checks that rounding errors don't add up. It draws sequences that should
come back exactly to the start: a constant sequence draws a regular octagon, and
`a, b, a, b, ...` closes after four pairs. It repeats each of them to about 80,000
terms. The end point can't be exactly (0, 0), because atan, cos and sin round. The
test therefore requires the miss to be under 1e-13 of the total path length; in
practice it is about 1e-16. This test found that the heading used to grow without
bound, losing precision as it went: after 8 million terms of a constant sequence
the miss was 1e-10 of the path. The heading is now kept between 0 and 2π.

## Notes for a web version

- The core library and `oeis.rs` can be used unchanged; only fetching differs.
- Browsers can't read OEIS b-files directly from another site: the b-file link
  redirects to storage that doesn't send CORS headers. The JSON record
  (`oeis::json_url`) does allow it, but only holds about 40 terms. A web version
  needs either a small proxy or to accept short sequences.

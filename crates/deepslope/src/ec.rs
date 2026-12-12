//! A toy elliptic curve over a small prime field, used as a number source.
//!
//! The curve is `y² = x³ + 7 (mod 1051)`: the same equation as Bitcoin's
//! secp256k1, but with a 4-digit prime instead of a 78-digit one. It has
//! 1093 points (counting the "point at infinity"), and 1093 is prime, so the
//! group is cyclic and every point except infinity generates all of it.
//!
//! The sequence is `G, 2G, 3G, ...` where `G = (3, 385)`, and we keep only
//! each point's y. Things worth knowing when you look at the picture:
//! - `kG` and `(1093 - k)G` are mirror images (same x, y and 1051 - y), so
//!   the second half of the cycle replays the first half backwards, with
//!   each y replaced by 1051 - y.
//! - After 1092 steps we reach infinity (no y; skipped) and the cycle repeats.
//! - y = 0 never occurs: such a point would have order 2, and 2 doesn't
//!   divide the prime 1093. So no zeros need handling.

/// A curve `y² = x³ + a·x + b` over the integers mod a prime `p`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Curve {
    pub p: u64,
    pub a: u64,
    pub b: u64,
}

/// A point on a curve; `None` is the point at infinity (the group's zero).
pub type EcPoint = Option<(u64, u64)>;

/// The toy curve: `y² = x³ + 7 (mod 1051)`, 1093 points.
pub const TOY: Curve = Curve { p: 1051, a: 0, b: 7 };
/// The toy curve's generator: the point with the smallest x.
pub const TOY_G: (u64, u64) = (3, 385);
/// Number of points on the toy curve, including infinity (prime).
pub const TOY_ORDER: usize = 1093;

impl Curve {
    pub fn contains(&self, (x, y): (u64, u64)) -> bool {
        let p = self.p;
        (y * y) % p == (x * x % p * x + self.a * x + self.b) % p
    }

    /// Group addition, the "chord and tangent" rule used in cryptography.
    pub fn add(&self, lhs: EcPoint, rhs: EcPoint) -> EcPoint {
        let p = self.p;
        // Infinity is the identity: O + Q = Q.
        let Some((x1, y1)) = lhs else { return rhs };
        let Some((x2, y2)) = rhs else { return lhs };
        // P + (-P): the line is vertical and meets the curve "at infinity".
        if x1 == x2 && (y1 + y2) % p == 0 {
            return None;
        }
        // 1. Slope of the line through the two points; for P + P, the slope
        //    of the tangent at P (from differentiating the curve equation).
        let slope = if (x1, y1) == (x2, y2) {
            (3 * x1 % p * x1 + self.a) % p * self.inverse(2 * y1 % p) % p
        } else {
            sub(y2, y1, p) * self.inverse(sub(x2, x1, p)) % p
        };
        // 2. That line meets the curve at exactly one more point; its x is
        //    slope² - x1 - x2.
        let x3 = sub(sub(slope * slope % p, x1, p), x2, p);
        // 3. Its y on the line would be y1 + slope·(x3 - x1). Flipping it
        //    over the x axis (negating y) gives the sum.
        let y3 = sub(slope * sub(x1, x3, p) % p, y1, p);
        Some((x3, y3))
    }

    /// Multiplicative inverse mod p (Fermat: n^(p-2), since p is prime).
    fn inverse(&self, n: u64) -> u64 {
        let (mut base, mut exp, mut out) = (n % self.p, self.p - 2, 1);
        while exp > 0 {
            if exp & 1 == 1 {
                out = out * base % self.p;
            }
            base = base * base % self.p;
            exp >>= 1;
        }
        out
    }

    /// y of `G, 2G, 3G, ...`, `count` terms. The point at infinity has no y
    /// and is skipped, as are points with y = 0 (zeros aren't allowed).
    pub fn y_sequence(&self, g: (u64, u64), count: usize) -> Vec<f64> {
        let mut out = Vec::with_capacity(count);
        let mut point: EcPoint = Some(g);
        while out.len() < count {
            if let Some((_, y)) = point {
                if y != 0 {
                    out.push(y as f64);
                }
            }
            point = self.add(point, Some(g));
            // If every point in G's cycle had y = 0 we'd never finish.
            if point == Some(g) && out.is_empty() {
                break;
            }
        }
        out
    }
}

/// `count` y values from the toy curve, starting at G.
pub fn toy_sequence(count: usize) -> Vec<f64> {
    TOY.y_sequence(TOY_G, count)
}

fn sub(a: u64, b: u64, p: u64) -> u64 {
    (a + p - b % p) % p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_is_on_curve_and_has_prime_order() {
        assert!(TOY.contains(TOY_G));
        let mut point = Some(TOY_G);
        let mut k = 1;
        while point.is_some() {
            assert!(TOY.contains(point.unwrap()), "{k}G is off the curve");
            point = TOY.add(point, Some(TOY_G));
            k += 1;
        }
        assert_eq!(k, TOY_ORDER);
    }

    #[test]
    fn doubling_matches_hand_calculation() {
        // 2G = (38, 617), checked by hand / independently.
        assert_eq!(TOY.add(Some(TOY_G), Some(TOY_G)), Some((38, 617)));
        // Adding a point to its mirror gives infinity.
        assert_eq!(TOY.add(Some((3, 385)), Some((3, 1051 - 385))), None);
        assert_eq!(TOY.add(None, Some(TOY_G)), Some(TOY_G));
    }

    #[test]
    fn sequence_skips_infinity_and_mirrors() {
        let ys = toy_sequence(2000);
        assert_eq!(ys.len(), 2000);
        assert_eq!(&ys[..4], &[385.0, 617.0, 779.0, 565.0]);
        assert!(ys.iter().all(|&y| y > 0.0 && y < 1051.0));
        // kG and (N-k)G are mirrors: y and 1051 - y (index k-1 and N-k-1).
        for k in 1..TOY_ORDER {
            assert_eq!(ys[k - 1] + ys[TOY_ORDER - k - 1], 1051.0);
        }
        // After N-1 finite points the cycle restarts at G.
        assert_eq!(ys[TOY_ORDER - 1], 385.0);
    }
}

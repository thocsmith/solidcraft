//! A target's chain of curves as one curve over 0 to 1, run the matched side's way: a single curve
//! by its own parameter, which keeps a spline a spline of its degree and knots, and several by
//! their length, so that the chain runs evenly over the places they meet.

use super::{invalid, ChainCurve};
use crate::error::Result;
use crate::math::{Vec3, EFF_ZERO};

/// The pieces each curve's length is added up over.
const PIECES: usize = 16;

/// Gauss and Legendre's five places and weights on -1 to 1.
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_08),
    (0.906_179_845_938_664, 0.236_926_885_056_189_08),
];

/// The most Newton steps that find the place at a length.
const STEPS: usize = 12;

/// How near one of [`PIECES`]' ends a break is that end.
const NEAR: f64 = 1e-9;

/// A piece of a curve, smooth inside.
struct Piece {
    curve: usize,
    /// The curve's parameter at its start and at its end.
    from: f64,
    to: f64,
    /// The chain's length before it.
    before: f64,
}

pub(super) struct Chain<'a> {
    curves: &'a [ChainCurve<'a>],
    pieces: Vec<Piece>,
    total: f64,
    /// The shares of the curves' run at which one ends and the next begins, or a curve or the
    /// target under it goes from one polynomial piece to the next; rising.
    breaks: Vec<f64>,
    /// Whether the side runs against the curves.
    pub(super) reversed: bool,
}

impl<'a> Chain<'a> {
    /// `curves` run from the one of `ends` (the side's start and end) to the other, whichever way
    /// puts the chain's ends nearer them. `breaks` has each curve's own, as
    /// [`super::SideAsk::breaks`]: no piece runs across one, since a length is added up, and a
    /// place found by it, only where the speed is smooth.
    pub(super) fn of(
        curves: &'a [ChainCurve<'a>],
        breaks: &[Vec<f64>],
        ends: [Vec3; 2],
    ) -> Result<Self> {
        let mut pieces = Vec::new();
        let mut total = 0.0;
        let mut broken = Vec::new();
        for (curve, _) in curves.iter().enumerate() {
            let even = |k: usize| k as f64 / PIECES as f64;
            let own: Vec<f64> = breaks.get(curve).map_or_else(Vec::new, |b| {
                let inside = b.iter().copied().filter(|x| *x > NEAR && *x < 1.0 - NEAR);
                inside.collect()
            });
            let mut cuts: Vec<f64> = (0..=PIECES).map(even).collect();
            for x in &own {
                if cuts.iter().all(|c| (c - x).abs() > NEAR) {
                    cuts.push(*x);
                }
            }
            cuts.sort_by(f64::total_cmp);
            for w in cuts.windows(2) {
                let &[from, to] = w else { continue };
                let breaks = own.iter().any(|x| (x - from).abs() <= NEAR);
                if breaks || (curve > 0 && !(from > 0.0)) {
                    broken.push((from, total));
                }
                pieces.push(Piece {
                    curve,
                    from,
                    to,
                    before: total,
                });
                total += length(curves, curve, from, to)?;
            }
        }
        if !(total > EFF_ZERO) || !total.is_finite() {
            return Err(invalid("the picked edges have no length"));
        }
        // One curve runs by its own parameter, several by their length.
        let share = |(from, before): (f64, f64)| {
            if curves.len() == 1 {
                from
            } else {
                before / total
            }
        };
        let mut chain = Self {
            curves,
            pieces,
            total,
            breaks: broken.into_iter().map(share).collect(),
            reversed: false,
        };
        let [a, b] = [chain.at(0.0)?.0, chain.at(1.0)?.0];
        let [start, stop] = ends;
        let off = |x: Vec3, y: Vec3| (x - start).length() + (y - stop).length();
        chain.reversed = off(b, a) < off(a, b);
        Ok(chain)
    }

    pub(super) const fn length(&self) -> f64 {
        self.total
    }

    /// The shares of the side at which the chain or the target under it may change from one smooth
    /// piece to the next.
    pub(super) fn breaks(&self) -> Vec<f64> {
        let along = |f: &f64| if self.reversed { 1.0 - f } else { *f };
        self.breaks.iter().map(along).collect()
    }

    /// The point at the share `f`, and the derivative by it.
    pub(super) fn at(&self, f: f64) -> Result<(Vec3, Vec3)> {
        let f = f.clamp(0.0, 1.0);
        let (f, sign) = if self.reversed {
            (1.0 - f, -1.0)
        } else {
            (f, 1.0)
        };
        if self.curves.len() == 1 {
            let (p, d) = value(self.curves, 0, f)?;
            return Ok((p, d * sign));
        }
        let (curve, x) = self.place(f)?;
        let (p, d) = value(self.curves, curve, x)?;
        let way = d
            .unitize()
            .map_err(|_| invalid("a picked edge that stands still"))?;
        Ok((p, way * (sign * self.total)))
    }

    /// The curve and its parameter at the share `f` of the length of several curves. The two ends are
    /// the curves' own ends, whatever a length is found to.
    fn place(&self, f: f64) -> Result<(usize, f64)> {
        if !(f > 0.0) {
            return Ok((0, 0.0));
        }
        if !(f < 1.0) {
            return Ok((self.curves.len().saturating_sub(1), 1.0));
        }
        let s = f * self.total;
        let after = self.pieces.partition_point(|p| p.before <= s);
        let piece = after.checked_sub(1).and_then(|i| self.pieces.get(i));
        let piece = piece.ok_or_else(|| invalid("the picked edges have no length"))?;
        let mut x = piece.from;
        for _ in 0..STEPS {
            let speed = value(self.curves, piece.curve, x)?.1.length();
            if !(speed > 0.0) {
                return Err(invalid("a picked edge that stands still"));
            }
            let reached = length(self.curves, piece.curve, piece.from, x)?;
            let step = (s - piece.before - reached) / speed;
            x = (x + step).max(piece.from).min(piece.to);
            if step.abs() <= 1e-15 {
                break;
            }
        }
        Ok((piece.curve, x))
    }

    /// How much the chain curves towards the unit vector `n`, square to it, at its start (`f` = 0)
    /// or end (1): its second derivative, from first ones at four places on the inside, over the
    /// square of its speed.
    pub(super) fn curvature(&self, f: f64, n: Vec3) -> Result<f64> {
        const STEP: f64 = 1e-3;
        let inwards = if f > 0.5 { -STEP } else { STEP };
        let d = |k: f64| -> Result<Vec3> { Ok(self.at(f + k * inwards)?.1) };
        let (d0, d1, d2, d3) = (d(0.0)?, d(1.0)?, d(2.0)?, d(3.0)?);
        let second = (d0 * -11.0 + d1 * 18.0 - d2 * 9.0 + d3 * 2.0) * (1.0 / (6.0 * inwards));
        Ok(second.dot(n) / d0.length_squared())
    }
}

fn value(curves: &[ChainCurve<'_>], i: usize, f: f64) -> Result<(Vec3, Vec3)> {
    let at = curves.get(i).and_then(|c| c(f));
    at.ok_or_else(|| invalid("a picked edge has no point"))
}

/// The length of curve `i` from `a` to `b`.
fn length(curves: &[ChainCurve<'_>], i: usize, a: f64, b: f64) -> Result<f64> {
    let (mid, half) = ((a + b) / 2.0, (b - a) / 2.0);
    let mut sum = 0.0;
    for (x, w) in GAUSS {
        sum += w * value(curves, i, mid + half * x)?.1.length();
    }
    Ok(sum * half)
}

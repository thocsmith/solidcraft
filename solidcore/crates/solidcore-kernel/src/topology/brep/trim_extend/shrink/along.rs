//! Whether an edge beside the moved one goes past it ([`goes_past`]) or stays near it
//! ([`stays_near`]): proved for every point of it, by its control hulls, not read at a few points.
//! A part of it past the moved edge between two points read would go with the edge, and the face
//! with it.

use crate::curve::curve::Curve;
use crate::curve::proximity::{foot_on, segment_distance, Overlap, PieceTubes};
use crate::error::Result;
use crate::geom::extent1d::Extent1d;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec3};

use super::heights::{halves, no_hull, spans, Piece, LEVEL, MAX_HALVINGS};
use super::OP;

/// Most pieces one edge is taken in beside another (a resource bound): two arcs of radius r along
/// each other take one for every sqrt(5 r tol) or so of their length.
pub(super) const MAX_PIECES: usize = 1 << 16;
/// The least cosine of the angle between the ways the moved edge moves at the two ends of a piece
/// beside it, for the piece to be read along one of them.
const ONE_WAY: f64 = 0.9;

/// How a point lies beside the moved edge: how far from it, whether past it, and the unit way the
/// edge moves there.
pub(super) struct On {
    pub distance: f64,
    pub past: bool,
    pub step: Vec3,
}

/// The moved edge, or the piece it is carried on by, as an edge beside it is held against it.
pub(super) struct Held<'c> {
    k: &'c Kernel,
    curve: &'c Curve,
    tubes: PieceTubes<'c>,
    ivl: Extent1d,
    ends: [(f64, Point3); 2],
}

impl<'c> Held<'c> {
    pub(super) fn of(k: &'c Kernel, curve: &'c Curve) -> Result<Self> {
        let ivl = curve.natural_interval();
        let end = |t: f64| -> Result<(f64, Point3)> { Ok((t, curve.evaluate_point(k, t)?)) };
        Ok(Self {
            k,
            curve,
            tubes: PieceTubes::of(curve).ok_or_else(no_hull)?,
            ivl,
            ends: [end(ivl.min())?, end(ivl.max())?],
        })
    }

    /// The foot of `p` on it, and how far that lies from `p`: an end of it where that is nearer than
    /// the drop's foot, or where the drop gives none ([`foot_on`]: its foot is where to look, not
    /// proved the nearest).
    pub(super) fn foot(&self, p: Point3) -> Result<(f64, f64)> {
        let mut best = foot_on(self.k, self.curve, &self.ivl, p)?;
        for (t, end) in self.ends {
            let d = (end - p).length();
            if best.is_none_or(|(_, b)| d < b) {
                best = Some((t, d));
            }
        }
        Ok(best.unwrap_or((self.ivl.min(), f64::INFINITY)))
    }

    /// The chord of its own piece between the feet of `a` and `z`, and how far that piece may lie
    /// from it. The feet only choose the piece: what is read off it holds for any.
    fn between(&self, [a, z]: [Point3; 2]) -> Result<Option<([Point3; 2], f64)>> {
        let ((s, _), (t, _)) = (self.foot(a)?, self.foot(z)?);
        self.piece(s.min(t), s.max(t))
    }

    /// The same of its piece from its parameter `s` to `t`, `s <= t`. A foot on a knot can come out
    /// one rounding before it. No number lies between the two, so the part up to the knot has no
    /// middle to find its span by, and gives no hull: the piece is then taken from the knot on.
    /// (Without that, an edge beside a fitted curve has no bound at its knots however short its
    /// pieces are.)
    pub(super) fn piece(&self, s: f64, t: f64) -> Result<Option<([Point3; 2], f64)>> {
        let found = self.tubes.over(s, t)?;
        if found.is_none() && s < t {
            return self.tubes.over(s.next_up(), t);
        }
        Ok(found)
    }

    /// No point within `reach` of the chord from `a` to `z` lies farther from it than this (as
    /// [`Curve::proved_near`] bounds two curves).
    fn bound(&self, ([a, z], reach): ([Point3; 2], f64)) -> Result<f64> {
        Ok(self
            .between([a, z])?
            .map_or(f64::INFINITY, |([p, q], own)| {
                reach + segment_distance(a, p, q).max(segment_distance(z, p, q)) + own
            }))
    }

    /// No point within `reach` of the chord from `a` to `z` lies farther along `step` than this from
    /// its own piece beside that chord.
    fn past(&self, ([a, z], reach): ([Point3; 2], f64), step: Vec3) -> Result<f64> {
        Ok(self
            .between([a, z])?
            .map_or(f64::INFINITY, |([p, q], own)| {
                let high = (a - p).dot(step).max((z - p).dot(step));
                high + reach + own - (q - p).dot(step).min(0.0)
            }))
    }
}

/// Whether `c` has a hull, which a proof here needs: a line, a conic or a spline.
pub(super) fn has_hull(c: &Curve) -> bool {
    PieceTubes::of(c).is_some()
}

/// The end of the first knot span of `c` from its parameter `from` toward `to`; `None` for a curve
/// without a hull.
pub(super) fn next_break(c: &Curve, from: f64, to: f64) -> Result<Option<f64>> {
    if !has_hull(c) {
        return Ok(None);
    }
    let pieces = spans(c, from.min(to), from.max(to))?;
    Ok(if to < from {
        pieces.last().map(|([a, _], _)| *a)
    } else {
        pieces.first().map(|([_, z], _)| *z)
    })
}

/// The part of an edge at each of its ends that [`left_over`] leaves to its pieces. A run is proved
/// whole or not at all, so two curves that part at an end alone would leave all of the edge to them.
const ENDS: f64 = 1.0 / 1024.0;

/// The pieces of `c` between its parameters `lo` and `hi` that are left to look at, once the run of
/// it along `on` is proved to lie within `tol` and a quarter of it from that by the closed bounds for
/// two arcs of one circle and two copies of one spline ([`Curve::certified_overlap`]): a few pieces
/// however long they are.
pub(super) fn left_over(
    k: &Kernel,
    c: &Curve,
    [lo, hi]: [f64; 2],
    on: &Curve,
    tol: f64,
) -> Result<Vec<Piece>> {
    let end = ENDS * (hi - lo);
    let inside = Extent1d::from_raw(lo + end, hi - end);
    let found = c.certified_overlap(k, &inside, on, &on.natural_interval(), (1.0 + LEVEL) * tol)?;
    let Overlap::Proved(run) = found else {
        return spans(c, lo, hi);
    };
    let [mine, _] = run.intervals;
    let mut left = spans(c, lo, mine.min())?;
    left.extend(spans(c, mine.max(), hi)?);
    Ok(left)
}

/// Whether `c` between its parameters `from` and `to` stays near `on` all the way, told to within a
/// quarter of `reach`: not farther from it than that.
///
/// # Errors
///
/// `Unsupported` for a curve without a hull, and where the pieces run out; a stop.
pub(super) fn stays_near(
    k: &Kernel,
    c: &Curve,
    [from, to]: [f64; 2],
    on: &Curve,
    reach: f64,
) -> Result<bool> {
    let tubes = PieceTubes::of(c).ok_or_else(no_hull)?;
    let held = Held::of(k, on)?;
    let mut pieces = left_over(k, c, [from.min(to), from.max(to)], on, reach)?;
    let mut taken = 0;
    while let Some(piece) = pieces.pop() {
        k.check_cancelled(OP)?;
        taken += 1;
        let [a, z] = piece.0;
        for t in [a, z] {
            if held.foot(c.evaluate_point(k, t)?)?.1 > reach {
                return Ok(false);
            }
        }
        let tube = tubes.over(a, z)?.ok_or_else(no_hull)?;
        if held.bound(tube)? > (1.0 + LEVEL) * reach {
            pieces.extend(halves(piece, taken, MAX_PIECES)?);
        }
    }
    Ok(true)
}

/// Whether `c`, between its parameter `from`, where it lies on the moved edge, and `to`, goes past
/// it, told to within a quarter of `tol`: more than `tol` past the curves `on`, the moved edge and
/// the piece it is carried on by. `beside` tells how a point lies beside them. What runs along them is
/// tried first by the closed bounds ([`left_over`]), up to where it seems to leave them; the rest
/// is halved until each piece, by its hull,
///
/// - lies nowhere farther along the way the edge moves than the part of the moved edge beside it, or
/// - starts on the side passed and does not reach the moved edge, or
/// - is no longer than a quarter of `tol`, its ends not past it.
///
/// # Errors
///
/// `Unsupported` for a curve without a hull, and where the pieces run out; a stop.
pub(super) fn goes_past(
    k: &Kernel,
    c: &Curve,
    [from, to]: [f64; 2],
    on: &[&Curve],
    beside: &dyn Fn(Point3) -> Result<Option<On>>,
    tol: f64,
) -> Result<bool> {
    let tubes = PieceTubes::of(c).ok_or_else(no_hull)?;
    let held = on
        .iter()
        .map(|on| Held::of(k, on))
        .collect::<Result<Vec<_>>>()?;
    // the nearest of them: its place, and how far it is
    let nearest = |p: Point3| -> Result<(usize, f64)> {
        let mut best = (0, f64::INFINITY);
        for (i, h) in held.iter().enumerate() {
            let (_, d) = h.foot(p)?;
            if d < best.1 {
                best = (i, d);
            }
        }
        Ok(best)
    };
    // where it leaves them, by halving (only a guess: what is before that is proved all the same)
    let mut last = to;
    if nearest(c.evaluate_point(k, to)?)?.1 > tol {
        let mut off = to;
        last = from;
        for _ in 0..MAX_HALVINGS {
            let mid = 0.5 * (last + off);
            if nearest(c.evaluate_point(k, mid)?)?.1 > tol {
                off = mid;
            } else {
                last = mid;
            }
        }
    }
    // (two curves that are one do not leave one another but at a knot)
    if last != to {
        let before = spans(c, from.min(last), from.max(last))?;
        let (knot, more) = if to < from {
            (before.first().map(|([_, z], _)| *z), before.len() > 1)
        } else {
            (before.last().map(|([a, _], _)| *a), before.len() > 1)
        };
        last = knot.filter(|_| more).unwrap_or(last);
    }
    let length = |pieces: &[Piece]| pieces.iter().map(|([a, z], _)| z - a).sum::<f64>();
    let (lo, hi) = (from.min(last), from.max(last));
    let mut pieces = spans(c, lo, hi)?;
    for on in on {
        let left = left_over(k, c, [lo, hi], on, tol)?;
        if length(&left) < length(&pieces) {
            pieces = left;
        }
    }
    pieces.extend(spans(c, last.min(to), last.max(to))?);
    let mut taken = 0;
    while let Some(piece) = pieces.pop() {
        k.check_cancelled(OP)?;
        taken += 1;
        let [a, z] = piece.0;
        let (p, q) = (c.evaluate_point(k, a)?, c.evaluate_point(k, z)?);
        let (at_p, at_q) = (beside(p)?, beside(q)?);
        let off = |on: &Option<On>| on.as_ref().filter(|on| on.distance > tol).map(|on| on.past);
        if off(&at_p) == Some(true) || off(&at_q) == Some(true) {
            return Ok(true);
        }
        let ([start, end], reach) = tubes.over(a, z)?.ok_or_else(no_hull)?;
        // all of it lies within this of its chord's middle
        let size = 0.5 * (end - start).length() + reach;
        let mut clear = 2.0 * size <= LEVEL * tol;
        if !clear && off(&at_p) == Some(false) {
            clear = nearest((start + end) * 0.5)?.1 > (1.0 + LEVEL) * size;
        }
        if let (false, Some(at_p), Some(at_q)) = (clear, &at_p, &at_q) {
            let (i, _) = nearest(p)?;
            if i == nearest(q)?.0 && at_p.step.dot(at_q.step) >= ONE_WAY {
                if let Some(h) = held.get(i) {
                    clear = h.past(([start, end], reach), at_p.step)? <= (1.0 + LEVEL) * tol;
                }
            }
        }
        if !clear {
            pieces.extend(halves(piece, taken, MAX_PIECES)?);
        }
    }
    Ok(false)
}

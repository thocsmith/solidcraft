//! Whether an edge runs along the moved one ([`first_off`]): proved for every point of it, by its
//! control hulls, not read at a few points. A part of it off the moved edge between two points read
//! would go with the edge, and the face with it.

use crate::curve::curve::Curve;
use crate::curve::proximity::{foot_on, segment_distance, Overlap, PieceTubes};
use crate::error::Result;
use crate::geom::extent1d::Extent1d;
use crate::kernel::Kernel;
use crate::math::Point3;

use super::heights::{halves, no_hull, spans, LEVEL, MAX_HALVINGS};
use super::OP;

/// The moved edge, or the piece it is carried on by, as an edge beside it is held against it.
struct Held<'c> {
    k: &'c Kernel,
    curve: &'c Curve,
    tubes: PieceTubes<'c>,
    ivl: Extent1d,
}

impl<'c> Held<'c> {
    fn of(k: &'c Kernel, curve: &'c Curve) -> Result<Self> {
        Ok(Self {
            k,
            curve,
            tubes: PieceTubes::of(curve).ok_or_else(no_hull)?,
            ivl: curve.natural_interval(),
        })
    }

    /// How far `p` lies from it.
    fn distance(&self, p: Point3) -> Result<f64> {
        Ok(foot_on(self.k, self.curve, &self.ivl, p)?.map_or(f64::INFINITY, |(_, d)| d))
    }

    /// No point within `reach` of the chord from `a` to `z` lies farther from it than this: the
    /// chord is held against the chord of its own piece between their feet, which that piece lies
    /// within its own reach of (as [`Curve::proved_near`] bounds two curves).
    fn bound(&self, ([a, z], reach): ([Point3; 2], f64)) -> Result<f64> {
        let (Some((s, _)), Some((t, _))) = (
            foot_on(self.k, self.curve, &self.ivl, a)?,
            foot_on(self.k, self.curve, &self.ivl, z)?,
        ) else {
            return Ok(f64::INFINITY);
        };
        let Some(([p, q], own)) = self.tubes.over(s.min(t), s.max(t))? else {
            return Ok(f64::INFINITY);
        };
        Ok(reach + segment_distance(a, p, q).max(segment_distance(z, p, q)) + own)
    }
}

/// Whether `c` has a hull, which a proof here needs: a line, a conic or a spline.
pub(super) fn has_hull(c: &Curve) -> bool {
    PieceTubes::of(c).is_some()
}

/// Whether all of `c` over `ivl` is proved to lie along `on` within `tol` and a quarter of it, by
/// the closed bounds for two arcs of one circle and two copies of one spline
/// ([`Curve::certified_overlap`]): a few pieces however long they are.
fn certified(k: &Kernel, c: &Curve, ivl: &Extent1d, on: &Curve, tol: f64) -> Result<bool> {
    let found = c.certified_overlap(k, ivl, on, &on.natural_interval(), (1.0 + LEVEL) * tol)?;
    Ok(match found {
        Overlap::Proved(run) => {
            let [mine, _] = run.intervals;
            mine.min() <= ivl.min() && mine.max() >= ivl.max()
        }
        _ => false,
    })
}

/// The first parameter found, following `c` from its parameter `start` to `to`, at which it lies
/// farther than `tol` from all the curves `on`; `None` where it is proved to lie along them all the
/// way, and up to the one found it is proved to: within `tol` and a quarter of it. Tried first are
/// the closed bounds ([`certified`]), over all of it or up to where it seems to leave them; else
/// each piece is bounded by its hull and the hull of what it runs along, and halved where the bound
/// is farther.
///
/// # Errors
///
/// `Unsupported` for a curve without a hull, and where neither is told in the most pieces an edge
/// is taken in; a stop.
pub(super) fn first_off(
    k: &Kernel,
    c: &Curve,
    [start, to]: [f64; 2],
    on: &[&Curve],
    tol: f64,
) -> Result<Option<f64>> {
    let tubes = PieceTubes::of(c).ok_or_else(no_hull)?;
    let held = on
        .iter()
        .map(|on| Held::of(k, on))
        .collect::<Result<Vec<_>>>()?;
    let off = |t: f64| -> Result<bool> {
        let p = c.evaluate_point(k, t)?;
        for h in &held {
            if h.distance(p)? <= tol {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if !off(start)? {
        // the last point on them and the first off them where it leaves, by halving: what parts
        // from them and comes back before that fails the bounds
        let (mut last, mut next) = (to, None);
        if off(to)? {
            let (mut near, mut far) = (start, to);
            for _ in 0..MAX_HALVINGS {
                let mid = 0.5 * (near + far);
                if off(mid)? {
                    far = mid;
                } else {
                    near = mid;
                }
            }
            (last, next) = (near, Some(far));
        }
        let run = Extent1d::from_raw(start.min(last), start.max(last));
        for on in on {
            if certified(k, c, &run, on, tol)? {
                return Ok(next);
            }
        }
    }
    let backward = to < start;
    // (taken from the end, the one at `start` last)
    let mut pieces = spans(c, start.min(to), start.max(to))?;
    if !backward {
        pieces.reverse();
    }
    let mut taken = 0;
    while let Some(piece) = pieces.pop() {
        k.check_cancelled(OP)?;
        taken += 1;
        let [a, z] = piece.0;
        // all before it is along
        let near = if backward { z } else { a };
        if off(near)? {
            return Ok(Some(near));
        }
        let tube = tubes.over(a, z)?.ok_or_else(no_hull)?;
        let mut along = false;
        for h in &held {
            along = along || h.bound(tube)? <= (1.0 + LEVEL) * tol;
        }
        if !along {
            let [mut next, mut last] = halves(piece, taken)?;
            if backward {
                std::mem::swap(&mut next, &mut last);
            }
            pieces.extend([last, next]);
        }
    }
    Ok(off(to)?.then_some(to))
}

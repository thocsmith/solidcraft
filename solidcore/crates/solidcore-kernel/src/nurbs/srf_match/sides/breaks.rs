//! Where a target changes along its chain from one polynomial piece to the next: between two of
//! these places everything a seam is measured by is smooth, across one of them it need not be.

use super::ChainCurve;
use crate::eval::{CurveEval, EvalSurface, SurfaceEval};

/// The places between two knots of the curve at which its place on the surface is read.
const PLACES: usize = 16;

/// The most times a stretch in which a knot of the surface is crossed is halved.
const HALVINGS: usize = 40;

/// How near a knot, as a share of the range of knots, a place counts as on it.
const ON: f64 = 1e-7;

/// How near two places, as shares of a curve, are one.
const ONE: f64 = 1e-7;

/// The shares of `curve`'s `range` (0 to 1, rising, the ends left out) at which the curve, or
/// `surface` under it, goes from one polynomial piece to the next: the curve's knots, and the
/// places where it crosses a line of knots of the surface. A curve that runs along such a line
/// does not cross it. A place at which the curve is off the surface by more than `reach` tells
/// nothing of the surface.
#[must_use]
pub fn breaks(curve: &CurveEval, range: [f64; 2], surface: &SurfaceEval, reach: f64) -> Vec<f64> {
    let [from, to] = range;
    let inner = |f: &f64| *f > ONE && *f < 1.0 - ONE;
    let mut own: Vec<f64> = match curve {
        CurveEval::Spline(c) => c.knots().to_vec(),
        CurveEval::Polyline(points) => (0..points.len()).map(|i| i as f64).collect(),
        _ => Vec::new(),
    }
    .iter()
    .map(|t| (t - from) / (to - from))
    .filter(inner)
    .collect();
    own.sort_by(f64::total_cmp);
    own.dedup_by(|b, a| *b - *a <= ONE);

    let knots = match surface {
        SurfaceEval::Eval(EvalSurface::Nurbs(n), _) => n.knots().clone(),
        SurfaceEval::Eval(EvalSurface::Revolved { profile, swap, .. }, _) => {
            let along = profile.knots().to_vec();
            if *swap {
                [Vec::new(), along]
            } else {
                [along, Vec::new()]
            }
        }
        _ => [Vec::new(), Vec::new()],
    };
    let at: ChainCurve<'_> = &|f| curve.interval_derivs(range, f);
    let mut out = own.clone();
    let stations = places(&own);
    let mut near = None;
    let read: Vec<(f64, [f64; 2])> = stations
        .into_iter()
        .filter_map(|f| {
            let (p, _) = at(f)?;
            let uv = surface.project(p, near, reach)?;
            near = Some(uv);
            Some((f, uv))
        })
        .collect();
    for (d, knots) in knots.iter().enumerate() {
        let (Some(first), Some(last)) = (knots.first(), knots.last()) else {
            continue;
        };
        let on = (last - first) * ON;
        let mut knots: Vec<f64> = knots.clone();
        knots.dedup();
        for knot in knots.iter().filter(|k| *k > first && *k < last) {
            // The side of the knot a place is on, 0 for one on it.
            let side = |uv: &[f64; 2]| match uv.get(d).map_or(0.0, |x| x - knot) {
                off if off > on => 1i8,
                off if off < -on => -1,
                _ => 0,
            };
            let mut before: Option<(f64, [f64; 2], i8)> = None;
            for (f, uv) in read.iter().filter(|(_, uv)| side(uv) != 0) {
                let now = side(uv);
                if let Some((mut a, hint, was)) = before.filter(|(.., was)| *was != now) {
                    let mut b = *f;
                    for _ in 0..HALVINGS {
                        let middle = 0.5 * (a + b);
                        if b - a <= ONE * 1e-3 {
                            break;
                        }
                        let uv =
                            at(middle).and_then(|(p, _)| surface.project(p, Some(hint), reach));
                        match uv.as_ref().map(side) {
                            Some(s) if s == was => a = middle,
                            Some(s) if s == now => b = middle,
                            // On the knot, or off the surface: no nearer to be told.
                            _ => (a, b) = (middle, middle),
                        }
                    }
                    out.push(0.5 * (a + b));
                }
                before = Some((*f, *uv, now));
            }
        }
    }
    out.retain(inner);
    out.sort_by(f64::total_cmp);
    out.dedup_by(|b, a| *b - *a <= ONE);
    out
}

/// 0, 1, the places `between` (rising) and [`PLACES`] - 1 more evenly in each stretch.
fn places(between: &[f64]) -> Vec<f64> {
    let ends: Vec<f64> = std::iter::once(0.0)
        .chain(between.iter().copied())
        .chain(std::iter::once(1.0))
        .collect();
    let mut out = vec![0.0];
    for w in ends.windows(2) {
        let &[a, b] = w else { continue };
        out.extend((1..PLACES).map(|i| a + (b - a) * (i as f64 / PLACES as f64)));
        out.push(b);
    }
    out
}

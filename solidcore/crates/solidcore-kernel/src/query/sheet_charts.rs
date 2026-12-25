//! What a mutual trim of a list reads off its sheets' surfaces: the curves two surfaces share
//! beyond the sheets as drawn ([`sections`]), and how far a surface can be asked for them
//! ([`runs_on`]).
//!
//! An analytic surface is whole as it is. A B-spline one ends at its box, and is carried on past
//! it as itself: its boundary span's polynomial, which is what a sheet extended there becomes. A
//! polynomial goes on for good only in name: past some length it has turned round, or the lines
//! that run out from the side have run together, and no curve on it means anything there. That
//! length is a property of the surface, side by side, and is read before any curve is asked for.
//! A sheet with a longer way to go at a side is left short there, and its user told; nothing is
//! tried first.

use crate::error::{Result, SolidError};
use crate::geom::extent2d::Extent2d;
use crate::kernel::Kernel;
use crate::math::{Point2, Point3, Vec3};
use crate::nurbs::b_spline_surface_n_lib::p2::EvaluateFlags;
use crate::surface::extend::Continuity;
use crate::surface::side::BoxSide;
use crate::surface::surface::p2::TsectCurveType;
use crate::surface::surface::p4::NoObject;
use crate::surface::surface::p5::DropPointOptions;
use crate::surface::surface::Surface;
use crate::topology::brep::trim_extend::curved::grown;

const OP: &str = "query::sheet_charts";
/// Lines out from a side that are followed, and the steps on each.
const LINES: u32 = 16;
const STEPS: u32 = 64;
/// The most a line out may turn from where it left the side: 45 degrees, as a sheet goes farther
/// than it is long only straight on.
const STRAIGHT: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// `s` carried on as itself by `reach` past every side of its box that has an outside; an analytic
/// surface stays of its kind.
///
/// # Errors
/// Those of [`Surface::extended_sides`].
pub fn carried_on(k: &Kernel, s: &Surface, reach: f64) -> Result<Surface> {
    grown(k, s, &BoxSide::ALL, Continuity::Natural, reach)
}

/// How far a surface carried on past its box runs on ([`runs_on`]).
#[derive(Debug, Clone)]
pub struct RunsOn {
    /// Past each side of the box, in [`BoxSide::ALL`]'s order, in lengths along the surface.
    pub far: [f64; 4],
    /// The parameters it runs on over: curves are asked for within these, and no farther.
    pub within: Extent2d,
}

/// How far along itself `on`, a surface carried on from the box `own`, goes on past each side of
/// that box ([`BoxSide::ALL`]'s order) before a line out from the side has turned 45 degrees, or
/// comes together with those beside it; at most to its own box. Zero at a side it isn't carried on
/// at. Read along lines from places spread evenly over the side.
///
/// # Errors
/// Those of the evaluation.
pub fn runs_on(k: &Kernel, on: &Surface, own: &Extent2d) -> Result<RunsOn> {
    let whole = on.natural_uv_domain_with_nurb(k)?;
    let (mut far, mut ends) = ([0.0; 4], [0.0; 4]);
    for ((side, far), end) in BoxSide::ALL.into_iter().zip(&mut far).zip(&mut ends) {
        let (mut least, mut part) = (f64::INFINITY, 1.0_f64);
        for i in 0..=LINES {
            let from = side.point(own, f64::from(i) / f64::from(LINES));
            let to = if side.is_u() {
                Point2::new(side.at(&whole), from.y)
            } else {
                Point2::new(from.x, side.at(&whole))
            };
            let (long, of) = line_out(k, on, side, from, to)?;
            (least, part) = (least.min(long), part.min(of));
        }
        *far = least;
        *end = side.at(own) + part * (side.at(&whole) - side.at(own));
    }
    let [u0, u1, v0, v1] = ends;
    Ok(RunsOn {
        far,
        within: Extent2d::from_bounds(u0, v0, u1, v1),
    })
}

/// The derivatives of `s` at `uv`, across the side (outward) and along it.
fn ways(k: &Kernel, s: &Surface, side: BoxSide, uv: Point2) -> Result<(Vec3, Vec3)> {
    let d = s.evaluate(k, uv, 1, 1, EvaluateFlags::default())?;
    let at = |i: usize, j: usize| {
        let found = d.get(i).and_then(|r| r.get(j)).copied();
        found.ok_or_else(|| SolidError::invalid_input(OP, "a surface's derivatives"))
    };
    let (u, v) = (at(1, 0)?, at(0, 1)?);
    let (across, along) = if side.is_u() { (u, v) } else { (v, u) };
    Ok((if side.is_high() { across } else { -across }, along))
}

/// The length of one line out, from `from` on the side to `to` on the outer box, as far as it runs
/// on, and the part of it that is.
fn line_out(
    k: &Kernel,
    s: &Surface,
    side: BoxSide,
    from: Point2,
    to: Point2,
) -> Result<(f64, f64)> {
    let (out, along) = ways(k, s, side, from)?;
    let (mut far, mut part) = (0.0, 0.0);
    let mut last = s.evaluate_point(k, from)?;
    for i in 1..=STEPS {
        let t = f64::from(i) / f64::from(STEPS);
        let uv = Point2::new(from.x + t * (to.x - from.x), from.y + t * (to.y - from.y));
        let (now, beside) = ways(k, s, side, uv)?;
        // Beside each other they have come together where the way along the side has turned back.
        let straight = now.dot(out) > STRAIGHT * now.length() * out.length();
        if !straight || beside.dot(along) <= 0.0 {
            break;
        }
        let here = s.evaluate_point(k, uv)?;
        far += here.distance(last);
        last = here;
        part = t;
    }
    Ok((far, part))
}

/// A curve two surfaces share, as a polyline.
#[derive(Debug, Clone, Default)]
pub struct Section {
    /// Its corners.
    pub points: Vec<Point3>,
    /// The parameters of each corner on the first surface and on the second.
    pub params: Vec<[Point2; 2]>,
    /// The farthest a corner lies from either.
    pub off: f64,
}

/// The curves the surfaces `a` and `b` cross each other along over the boxes `over`, found to within `near`, as
/// polylines no farther than `chord` from them, each corner with its foot on both surfaces.
///
/// # Errors
/// Those of the intersection and of the feet; `InvalidInput` where a corner has no foot.
pub fn sections(
    k: &Kernel,
    [a, b]: [&Surface; 2],
    [on_a, on_b]: [&Extent2d; 2],
    near: f64,
    chord: f64,
) -> Result<Vec<Section>> {
    let edges = [true, true];
    let found = a.global_surface_intersect(k, on_a, b, on_b, edges, Some(near), None)?;
    let foot = |s: &Surface, on: &Extent2d, p: Point3| {
        let d = s.drop_point::<NoObject>(k, p, on, &DropPointOptions::default())?;
        if d.success {
            Ok((d.result_uv, d.gap))
        } else {
            Err(SolidError::invalid_input(
                OP,
                "a shared curve off its surface",
            ))
        }
    };
    let mut out = Vec::new();
    for (i, c) in found.curves_3d.iter().enumerate() {
        // Where the two only touch along a curve, neither parts the other.
        if found.curve_types.get(i) == Some(&TsectCurveType::Tangent) {
            continue;
        }
        let line = c.tessellate(k, &c.natural_interval(), chord, TURN, 1)?;
        let mut section = Section::default();
        for p in line.points {
            let ((ua, off_a), (ub, off_b)) = (foot(a, on_a, p)?, foot(b, on_b, p)?);
            section.points.push(p);
            section.params.push([ua, ub]);
            section.off = section.off.max(off_a).max(off_b);
        }
        // A place where the two only touch is no curve.
        if section.points.len() > 1 {
            out.push(section);
        }
    }
    Ok(out)
}

/// The most the polyline of a shared curve turns at a corner, in degrees.
const TURN: f64 = 5.0;

#[cfg(test)]
#[path = "sheet_charts_tests.rs"]
mod tests;

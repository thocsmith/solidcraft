//! A neighbour of the picked edge that lies on a sheet beside the face, carried on along that sheet
//! ([`section`]): along the curve the face's surface, continued, shares with it.
//!
//! Not upstream. A side that another sheet made (an upright face cut by the sheet it stands on)
//! goes on where that sheet goes on, not where its own tangent points. From the corner it is
//! followed face by face over the sheet:
//! - on a face, along a curve the two surfaces share through the point reached, both continued as
//!   themselves as far as the side can go, up to where the curve leaves the face: the first of its
//!   crossings with the face's edges past which the curve, half way to the next crossing, is off the
//!   face;
//! - from there over the face that has the point there and that the curve stays on. Of several,
//!   the one that turns least. Across a crease of the sheet the side turns with it, and is two
//!   curves;
//! - where no face goes on, the sheet has ended: on along the last face's surface, continued. The
//!   side then has no kink at the sheet's end. The caller says that it ended. Past a gap in the
//!   sheet it stays on that surface: it is not taken up by the faces behind the gap.
//!
//! A side cut by a plane goes on in that plane the same way, a plane that never ends
//! ([`plane_of`]).
//!
//! The curves are traced to a tenth of the body's tolerance ([`intersect_surfaces_within`]). The
//! first starts at the corner itself: the old side is as near the sheet as the cut that made it,
//! and its end is where the new stretch joins it.
//!
//! Deviations: none (no upstream counterpart). No recursion.

use std::cell::RefCell;

use crate::curve::curve::Curve;
use crate::error::intersect::IntersectFailure;
use crate::error::{native_failure, Result, SolidError};
use crate::geom::extent2d::Extent2d;
use crate::geom::global_solver::SolverOperation;
use crate::intersect::api_intersectors::intersect_surfaces_within;
use crate::kernel::Kernel;
use crate::math::{Point3, Vec2, Vec3};
use crate::nurbs::b_spline_curve_n_lib::TrimMode;
use crate::primitive::api_curves::create_line_segment;
use crate::query::face::p1::point_on_face;
use crate::surface::extend::Continuity;
use crate::surface::plane::Plane;
use crate::surface::side::BoxSide;
use crate::surface::surface::Surface;
use crate::topology::brep::p3::brep_copy;
use crate::topology::face::p4 as fp4;
use crate::topology::{Brep, EdgeId, FaceId};

use super::curved::{grown, piece, put, spline_of};
use super::{crossings, is_straight, unsupported, Use};

/// The most curves a side is followed along: a sheet of more faces under one side is refused.
const MAX_PIECES: usize = 256;

/// The cosine of the largest angle a side turns by where it goes on (84 degrees): past it the
/// curve goes back along the side it came by, or off across it.
const LEAST_TURN_COS: f64 = 0.1;

/// The sine of the least angle (1 degree) between the face and a plane for the two to share a curve
/// the side can be held to.
const LEAST_CROSSING_SIN: f64 = 0.017_452_406_437_283_5;

/// Chords a curve's length is added up from.
const LENGTH_STEPS: u32 = 16;

/// A neighbour of the picked edge and the sheet it lies on.
#[derive(Clone, Copy, Debug)]
pub struct SideOn<'a> {
    /// The neighbour, an edge of the face's outer loop next to the picked one.
    pub edge: EdgeId,
    /// The sheet or solid it lies on.
    pub sheet: &'a Brep,
    /// How near the neighbour lies to it (no less than the body's tolerance): as near as the cut
    /// that made it.
    pub within: f64,
}

/// What a neighbour is carried on along.
pub(super) enum On {
    /// A sheet, a copy of its own to ask points of.
    Sheet(RefCell<Brep>),
    /// The plane through a point of this unit normal.
    Plane(Point3, Vec3),
}

/// What one neighbour of the picked edge lies on, and how near.
pub(super) struct Beside {
    on: On,
    within: f64,
}

impl Beside {
    /// The sheet of `sides` that `neighbour` lies on, if any.
    pub(super) fn of(
        k: &mut Kernel,
        sides: &[SideOn<'_>],
        neighbour: EdgeId,
        tol: f64,
    ) -> Result<Option<Self>> {
        let Some(side) = sides.iter().find(|s| s.edge == neighbour) else {
            return Ok(None);
        };
        Ok(Some(Self {
            on: On::Sheet(RefCell::new(brep_copy(k, side.sheet)?)),
            within: side.within.max(tol),
        }))
    }
}

/// The plane the curved neighbour `u` was cut by, if its curve lies in one within `within` and that
/// plane crosses the face, whose unit normal at the neighbour's corner is `normal`, there. A
/// straight neighbour lies in many planes and names none, and one in the face's own tangent plane
/// is no cut.
pub(super) fn plane_of(k: &Kernel, u: &Use, normal: Vec3, within: f64) -> Result<Option<Beside>> {
    if is_straight(&u.curve, 10.0 * within)? {
        return Ok(None);
    }
    let found = u.curve.is_planar(k, within)?;
    let Ok(n) = found.normal.unitize() else {
        return Ok(None);
    };
    let crosses = n.cross(normal).length() > LEAST_CROSSING_SIN;
    Ok((found.is_planar && crosses).then_some(Beside {
        on: On::Plane(found.point, n),
        within,
    }))
}

/// A way on along a curve from a point of it.
struct Leaving<'c> {
    curve: &'c Curve,
    from: f64,
    /// The curve's end that way.
    to: f64,
    /// The cosine of the angle it turns by from the way the side came.
    straightness: f64,
}

/// The curves along which a neighbour that lies on `beside`, ending at `from` on its way `heading`
/// (unit), is carried on over `s` (the face's surface, continued), each running on from the end of
/// the one before it, `reach` long together or more, or as far as they go.
///
/// # Errors
///
/// `Unsupported` where the two surfaces share no curve that goes on from the corner, or the sheet
/// has too many faces under the side; those of the intersections.
pub(super) fn section(
    k: &Kernel,
    s: &Surface,
    beside: &Beside,
    from: Point3,
    heading: Vec3,
    reach: f64,
    tol: f64,
) -> Result<Vec<Curve>> {
    let sheet = match &beside.on {
        On::Plane(origin, normal) => {
            // twice as wide as the side can go
            let plane = plane_about(
                from - *normal * (from - *origin).dot(*normal),
                *normal,
                heading,
                2.0 * reach,
            )?;
            let shared = shared_curves(k, s, &plane, tol)?;
            let way = best(ways_on(k, &shared, from, heading, beside.within, tol)?)
                .ok_or_else(no_way_on)?;
            return Ok(vec![run_from(k, &way, way.to, from, beside.within, tol)?]);
        }
        On::Sheet(sheet) => sheet,
    };
    let walk = walk(k, s, sheet, beside.within, from, heading, reach, tol)?;
    if walk.curves.is_empty() {
        return Err(no_way_on());
    }
    Ok(walk.curves)
}

fn no_way_on() -> SolidError {
    unsupported(
        "the face's surface and the body its side lies on share no curve that goes on past the side's end (one ends there, or they cross at too small an angle to tell)",
    )
}

/// Where a side goes over a sheet ([`walk`]).
struct Walk {
    /// The curves it runs on along, each from the end of the one before it.
    curves: Vec<Curve>,
    /// Points along those of them that are on the sheet, and how long they are together.
    on: Vec<Point3>,
    length: f64,
}

/// The last curve of a [`walk`].
struct Last {
    /// Its face, and its place among the curves shared with that.
    face: FaceId,
    place: usize,
    /// The parameters it runs between there.
    from: f64,
    to: f64,
    /// Where it starts, and how long the curves before it are.
    start: Point3,
    before: f64,
}

/// The way over `sheet` of a side that lies within `within` of it ([`section`]). It ends whatever the
/// curves are: every step but one that lengthens the last curve adds a curve, every step makes the
/// way longer or is the last, and there are at most [`MAX_PIECES`].
#[allow(clippy::too_many_arguments)]
fn walk(
    k: &Kernel,
    s: &Surface,
    sheet: &RefCell<Brep>,
    within: f64,
    from: Point3,
    heading: Vec3,
    reach: f64,
    tol: f64,
) -> Result<Walk> {
    // each face's surface, continued as itself as far as the side can go, met with the face's
    let faces = sheet.borrow().face_list().to_vec();
    let mut shared: Vec<(FaceId, Vec<Curve>)> = Vec::new();
    let mut out = Walk {
        curves: Vec::new(),
        on: Vec::new(),
        length: 0.0,
    };
    let (mut at, mut way, mut run) = (from, heading, 0.0_f64);
    let mut ended = false;
    let mut last: Option<Last> = None;
    for _ in 0..MAX_PIECES {
        if run >= reach {
            return Ok(out);
        }
        let near = if out.curves.is_empty() {
            within.max(10.0 * tol)
        } else {
            10.0 * tol
        };
        let under = last.as_ref().map(|l| l.face);
        let mut here: Vec<FaceId> = Vec::new();
        for &f in &faces {
            if ended {
                break;
            }
            if point_on_face(k, &mut sheet.borrow_mut(), f, at, near)?.is_some() {
                here.push(f);
            }
        }
        here.extend(under.filter(|f| !here.contains(f)));
        for &f in &here {
            if !shared.iter().any(|(g, _)| *g == f) {
                shared.push((f, face_curves(k, s, &sheet.borrow(), f, reach, tol)?));
            }
        }
        // the way on that stays on its face, and how far; where none does, the sheet ends here
        let mut on: Option<(FaceId, Leaving<'_>, f64)> = None;
        let mut past: Option<(FaceId, Leaving<'_>, f64)> = None;
        for &f in &here {
            let Some((_, curves)) = shared.iter().find(|(g, _)| *g == f) else {
                continue;
            };
            for leaving in ways_on(k, curves, at, way, near, tol)? {
                let stop = if ended {
                    None
                } else {
                    stays_to(k, sheet, f, &leaving, at, near, tol)?
                };
                let (best, to) = match stop {
                    Some(to) => (&mut on, to),
                    // past the sheet's end only the face the side came by goes on
                    None if under.is_none_or(|u| u == f) => (&mut past, leaving.to),
                    None => continue,
                };
                if best
                    .as_ref()
                    .is_none_or(|(_, b, _)| leaving.straightness > b.straightness)
                {
                    *best = Some((f, leaving, to));
                }
            }
        }
        ended = on.is_none();
        let Some((f, leaving, to)) = on.or(past) else {
            // nowhere to go on: as far as it went
            return Ok(out);
        };
        let place = shared
            .iter()
            .find(|(g, _)| *g == f)
            .and_then(|(_, curves)| curves.iter().position(|c| std::ptr::eq(c, leaving.curve)))
            .ok_or_else(|| SolidError::invalid_input(super::OP, "a shared curve of no face"))?;
        // past the sheet's end along the same curve it is one curve, not two; from a closed curve's
        // seam, where the way on starts at the curve's other end, it is a new one
        let whole = leaving.curve.natural_interval();
        let half = 0.5 * (whole.max() - whole.min());
        let goes_on = |l: &Last| {
            l.face == f
                && l.place == place
                && (l.to - leaving.from).abs() < half
                && (l.to > l.from) == (to > leaving.from)
        };
        let joined = last.take().filter(|l| ended && goes_on(l));
        let lengthens = joined.is_some();
        let (start, from, near, before) = match joined {
            Some(l) => (l.start, l.from, within.max(10.0 * tol), l.before),
            None => (at, leaving.from, near, run),
        };
        let curve = run_from(k, &Leaving { from, ..leaving }, to, start, near, tol)?;
        let long = before + length(k, &curve)?;
        if long <= run + tol {
            // no farther than it was
            return Ok(out);
        }
        if lengthens {
            out.curves.pop();
        }
        if !ended {
            out.on.extend(along(k, &curve)?);
            out.length = long;
        }
        last = Some(Last {
            face: f,
            place,
            from,
            to,
            start,
            before,
        });
        let span = curve.natural_interval();
        at = curve.evaluate_point(k, span.max())?;
        way = heading_at(k, &curve, span.max(), true, 1.0)?;
        run = long;
        out.curves.push(curve);
    }
    if run >= reach {
        return Ok(out);
    }
    Err(unsupported(
        "a side over more faces of a sheet than are followed",
    ))
}

/// How far a sheet carries a side ([`carried`]).
#[derive(Clone, Debug)]
pub struct Carried {
    /// How long the side runs on over the sheet from its corner before the sheet ends.
    pub length: f64,
    /// Points along that, from the corner on; none where the sheet ends at the corner.
    pub along: Vec<Point3>,
}

/// How far the sheet of `side`, an edge next to `e` on the outer loop of face `f` of `b`, carries it
/// on past their corner before the sheet ends, up to about `reach` ([`section`]'s way, nothing
/// built). For a side that lies on several, to choose between them.
///
/// # Errors
///
/// `InvalidInput` for a face without a surface or edges not next to each other on its outer loop;
/// `Unsupported` for a sheet of too many faces under the side; those of the intersections.
pub fn carried(
    k: &mut Kernel,
    b: &Brep,
    f: FaceId,
    e: EdgeId,
    side: SideOn<'_>,
    reach: f64,
) -> Result<Carried> {
    let tol = b.tolerance();
    let own = b
        .face(f)?
        .surface
        .as_ref()
        .ok_or_else(|| SolidError::invalid_input(super::OP, "a face without a surface"))?;
    let loops = super::loops_of(k, b, f)?;
    let outer = loops
        .first()
        .ok_or_else(|| SolidError::invalid_input(super::OP, "a face without loops"))?;
    let n = outer.len();
    let next_to = |i: usize| outer.get(i % n).filter(|u| u.edge == side.edge);
    let at = outer.iter().position(|u| u.edge == e);
    let found = at.and_then(|at| {
        let before = next_to(at + n - 1).map(|u| (u, true));
        before.or_else(|| next_to(at + 1).map(|u| (u, false)))
    });
    let Some((u, before)) = found else {
        return Err(SolidError::invalid_input(
            super::OP,
            "a side not next to the edge on the face's outer loop",
        ));
    };
    let (from, heading) = if before {
        (u.end(k)?, u.direction(k, true)?)
    } else {
        (u.start(k)?, -u.direction(k, false)?)
    };
    let whole = native_failure(grown(k, own, &BoxSide::ALL, Continuity::Natural, reach))?;
    let s = whole.as_ref().unwrap_or(own);
    let sheet = RefCell::new(brep_copy(k, side.sheet)?);
    let walk = walk(
        k,
        s,
        &sheet,
        side.within.max(tol),
        from,
        heading,
        reach,
        tol,
    )?;
    Ok(Carried {
        length: walk.length,
        along: walk.on,
    })
}

/// A plane face `half` wide each way about `at`, of unit normal `normal`.
fn plane_about(at: Point3, normal: Vec3, along: Vec3, half: f64) -> Result<Surface> {
    let x = (along - normal * along.dot(normal))
        .unitize()
        .map_err(|_| unsupported("a side that leaves square to the plane it was cut by"))?;
    let y = normal.cross(x);
    let dom = Extent2d::from_bounds(-half, -half, half, half);
    Ok(Surface::from(Plane::new(
        at,
        x,
        y,
        Vec2::new(1.0, 1.0),
        &dom,
    )))
}

/// The curves `s` shares with the surface of face `f` of `sheet`, continued as itself by `reach`
/// past every side of its box (as far as it goes, where that is less).
fn face_curves(
    k: &Kernel,
    s: &Surface,
    sheet: &Brep,
    f: FaceId,
    reach: f64,
    tol: f64,
) -> Result<Vec<Curve>> {
    let own = sheet
        .face(f)?
        .surface
        .as_ref()
        .ok_or_else(|| unsupported("a face without a surface under the side"))?;
    let whole = native_failure(grown(k, own, &BoxSide::ALL, Continuity::Natural, reach))?;
    shared_curves(k, s, whole.as_ref().unwrap_or(own), tol)
}

/// The curves two surfaces share, traced to a tenth of `tol`; none where they don't meet.
fn shared_curves(k: &Kernel, a: &Surface, b: &Surface, tol: f64) -> Result<Vec<Curve>> {
    let (curves, status) = intersect_surfaces_within(k, a, b, Some(0.1 * tol));
    match status {
        Err(e)
            if matches!(
                e.intersect_failure(),
                Some(IntersectFailure::NoIntersection)
            ) =>
        {
            Ok(Vec::new())
        }
        status => {
            // a stop or a port defect is passed on; of a search that failed part way the curves it
            // had found are curves they share
            native_failure(status)?;
            Ok(curves)
        }
    }
}

/// The unit direction `c` runs in at `t`, read from below it (`from_left`), times `sign`.
fn heading_at(k: &Kernel, c: &Curve, t: f64, from_left: bool, sign: f64) -> Result<Vec3> {
    let d = c.evaluate(k, t, 1, from_left, true)?;
    d.get(1)
        .and_then(|d| (*d * sign).unitize().ok())
        .ok_or_else(|| unsupported("a curve two surfaces share without a tangent"))
}

/// The ways on along `curves` from `at`, which lies within `near` of them, that turn by less than
/// [`LEAST_TURN_COS`] says from `way` and go farther than the tolerance.
fn ways_on<'c>(
    k: &Kernel,
    curves: &'c [Curve],
    at: Point3,
    way: Vec3,
    near: f64,
    tol: f64,
) -> Result<Vec<Leaving<'c>>> {
    let mut out = Vec::new();
    for curve in curves {
        let span = curve.natural_interval();
        let least = SolverOperation::Minimize;
        let foot = curve.drop_point(k, &span, at, None, near, None, least)?;
        if !(foot.success && foot.distance <= near) {
            continue;
        }
        let (first, last) = (
            curve.evaluate_point(k, span.min())?,
            curve.evaluate_point(k, span.max())?,
        );
        let closed = (last - first).length() <= tol;
        let at_seam = closed && (first - at).length() <= near.max(tol);
        for forward in [true, false] {
            // from a closed curve's seam it goes on either way round
            let (from, to) = match (at_seam, forward) {
                (true, true) => (span.min(), span.max()),
                (true, false) => (span.max(), span.min()),
                (false, true) => (foot.parameter, span.max()),
                (false, false) => (foot.parameter, span.min()),
            };
            if from == to {
                continue;
            }
            let half = curve.evaluate_point(k, 0.5 * (from + to))?;
            let end = curve.evaluate_point(k, to)?;
            if (half - at).length() <= near && (end - at).length() <= near {
                continue;
            }
            let sign = if forward { 1.0 } else { -1.0 };
            let straightness = heading_at(k, curve, from, !forward, sign)?.dot(way);
            if straightness > LEAST_TURN_COS {
                out.push(Leaving {
                    curve,
                    from,
                    to,
                    straightness,
                });
            }
        }
    }
    Ok(out)
}

/// The way that turns least.
fn best(ways: Vec<Leaving<'_>>) -> Option<Leaving<'_>> {
    ways.into_iter()
        .max_by(|a, b| a.straightness.total_cmp(&b.straightness))
}

/// The parameter up to which `leaving`, from `at`, stays on face `f` of `sheet`: the last of its
/// crossings with the face's edges, or its end, up to which every stretch between two of them has its
/// middle on the face within `near`. `None` where it leaves the face at once. Crossings within `near`
/// of each other are one: a side that starts `near` the sheet can start a little short of the edge
/// it stands on.
#[allow(clippy::too_many_arguments)]
fn stays_to(
    k: &Kernel,
    sheet: &RefCell<Brep>,
    f: FaceId,
    leaving: &Leaving<'_>,
    at: Point3,
    near: f64,
    tol: f64,
) -> Result<Option<f64>> {
    let mut stops: Vec<f64> = Vec::new();
    {
        let b = sheet.borrow();
        for e in fp4::edges(&b, f, None, false, None)? {
            let edge = b.edge(e)?;
            let Some(curve) = edge.curve.as_ref() else {
                continue;
            };
            let mut curve = curve.copy(k)?;
            let mut span = edge.interval;
            curve.trim(k, &mut span, TrimMode::Silent)?;
            // (one the side runs along, a border of the sheet, can have no crossing to find)
            let found = native_failure(crossings(k, leaving.curve, &curve, at, tol))?;
            stops.extend(found.into_iter().flatten().map(|(_, _, t)| t));
        }
    }
    let forward = leaving.to > leaving.from;
    let ahead = |t: f64| {
        if forward {
            t - leaving.from
        } else {
            leaving.from - t
        }
    };
    let whole = ahead(leaving.to);
    stops.retain(|t| ahead(*t) > 0.0 && ahead(*t) < whole);
    stops.push(leaving.to);
    stops.sort_by(|a, b| ahead(*a).total_cmp(&ahead(*b)));
    let (mut stays, mut last) = (None, leaving.from);
    let mut start = at;
    for stop in stops {
        let end = leaving.curve.evaluate_point(k, stop)?;
        if (end - start).length() <= near && stop != leaving.to {
            continue;
        }
        let middle = leaving.curve.evaluate_point(k, 0.5 * (last + stop))?;
        if point_on_face(k, &mut sheet.borrow_mut(), f, middle, near)?.is_none() {
            break;
        }
        (stays, last, start) = (Some(stop), stop, end);
    }
    Ok(stays)
}

/// `leaving`'s curve up to `to`, run from `at`, its first point brought there (it is within `near`).
fn run_from(
    k: &Kernel,
    leaving: &Leaving<'_>,
    to: f64,
    at: Point3,
    near: f64,
    tol: f64,
) -> Result<Curve> {
    let end = leaving.curve.evaluate_point(k, to)?;
    let part = piece(k, leaving.curve, leaving.from, to)?;
    if is_straight(&part, 0.1 * tol)? {
        return Ok(Curve::from(create_line_segment(at, end)?));
    }
    let mut spline = spline_of(k, &part, tol)?
        .ok_or_else(|| unsupported("a curve two surfaces share of a kind that is no spline"))?;
    if to < leaving.from {
        let whole = spline.natural_interval();
        spline.reverse_parameterization(&whole)?;
    }
    let start = spline.evaluate_point(spline.natural_interval().min())?;
    let gap = (start - at).length();
    if gap > near.max(tol) {
        return Err(SolidError::invalid_input(
            super::OP,
            "a curve two surfaces share that starts off the side's end",
        ));
    }
    if gap > 0.1 * tol {
        let (_, weights) = spline.control_polygon()?;
        put(&mut spline, &weights, 0, at)?;
    }
    Ok(Curve::from(spline))
}

/// Points along `c`, its ends among them, [`LENGTH_STEPS`] chords.
fn along(k: &Kernel, c: &Curve) -> Result<Vec<Point3>> {
    let span = c.natural_interval();
    (0..=LENGTH_STEPS)
        .map(|i| c.evaluate_point(k, span.evaluate(f64::from(i) / f64::from(LENGTH_STEPS))))
        .collect()
}

/// About how long `c` is: its chords added up.
fn length(k: &Kernel, c: &Curve) -> Result<f64> {
    let points = along(k, c)?;
    let chords = points.iter().zip(points.iter().skip(1));
    Ok(chords.map(|(a, z)| (*z - *a).length()).sum())
}

#[cfg(test)]
#[path = "beside_tests.rs"]
mod tests;

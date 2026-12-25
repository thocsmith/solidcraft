//! A sheet's boundary as signed simple loops (tangency-labs/solidcraft#32961).
//!
//! Stage S2 gives each sheet of `Σ` a closed loop of mitre edges. Past the distance at which a
//! face, or one of its edges, closes, that loop is no longer simple: the face's own loop runs
//! the other way round, and the step wall at its free edge is a bow tie, its two end rulings
//! crossing where the edge closed. As a chain the loop still bounds what `Σ` needs there: the
//! part it turns about counter-clockwise once, less the part it turns about clockwise. A B-rep
//! face can hold neither a reversed nor a crossing loop, so this module takes the loop apart
//! into the simple loops it is the sum of, each with the side it turns about. Every one is a
//! face of its own in the arrangement, and the winding numbers add them up again.
//!
//! The decomposition is the usual one of a closed walk. The edges are cut where they cross, and
//! where one runs along another, at the ends of the stretch they share. The walk then gives up a
//! cycle each time it comes back to a place it has been. Each cycle visits no place twice, so it
//! does not cross itself, and the cycles together use every piece once, in the direction the walk
//! took it. One that encloses nothing (a stretch run along and back) is left out.
//!
//! Upstream: none (solidcore-native, tangency-labs/solidcraft#13827 §1.3).
//!
//! | Rust             | Upstream |
//! |------------------|----------|
//! | [`signed_loops`] | none     |
//!
//! Deviations: not upstream. Pure functions; cancellation polled per pair of edges.

use solidcore_kernel::curve::curve::{Curve, CurveKind};
use solidcore_kernel::error::offset::OffsetFailure;
use solidcore_kernel::error::Result;
use solidcore_kernel::geom::extent1d::Extent1d;
use solidcore_kernel::geom::extent3d::Extent3d;
use solidcore_kernel::geom::vector3d::{Point3, Vec3};
use solidcore_kernel::intersect::api_intersectors::curve_crossings;
use solidcore_kernel::kernel::Kernel;
use solidcore_kernel::math::clamp_to;
use solidcore_kernel::surface::surface::p2::{Surface, SurfaceKind};

use super::super::mitres::edges::orient_trimmed_curve;
use super::super::mitres::{EdgeDirection, MitreKind, MitreLoop, RawOffsetSurface, TrimmedSheet};
use super::{failed, surface_natural_normal_at, OP};

/// One simple loop of a sheet's boundary chain: its curves in order, each running along the
/// loop, and whether the side it turns about counter-clockwise (its outward side in `Σ`) is
/// against the surface's natural normal.
#[derive(Debug, Clone)]
pub(super) struct SignedLoop {
    pub(super) curves: Vec<Curve>,
    pub(super) outward_reversed: bool,
}

/// One edge of a loop, or a part of one between two crossings, running along the loop.
#[derive(Debug, Clone)]
struct Piece {
    curve: Curve,
    interval: Extent1d,
    /// The places it runs between, as indices into the loop's places.
    from: usize,
    to: usize,
}

/// The boundary of `sheet` as signed simple loops, or `None` where its loops are what a face can
/// hold as they are: simple, the outer loop turning about the sheet's outward side and each hole
/// about the other.
///
/// Also `None`, for the arrangement to judge as it always did, where a loop's side is not read
/// here: a loop that runs both ways along a seam (a face closed round its surface), a sheet of a
/// sphere or torus (a loop does not say which of the two parts it bounds), and a curved sheet
/// with holes. A loop of those that did turn over leaves the winding numbers inconsistent, which
/// S3 refuses.
///
/// # Errors
///
/// A cancellation; curve intersection, trim and evaluation errors; [`OffsetFailure::Defect`] for
/// a loop that names an edge `raw` does not hold or that is not closed.
pub(super) fn signed_loops(
    k: &Kernel,
    raw: &RawOffsetSurface,
    sheet: &TrimmedSheet,
) -> Result<Option<Vec<SignedLoop>>> {
    let near = place_tolerance(raw.tolerance);
    let planar = sheet
        .surface
        .is_planar(k, raw.tolerance.max(1e-7))?
        .is_planar;
    let loops = sheet.loops.iter().filter(|lp| !lp.edges.is_empty());
    if !planar
        && (loops.clone().count() > 1
            || matches!(
                sheet.surface.kind(),
                SurfaceKind::Sphere(_) | SurfaceKind::Torus(_)
            ))
    {
        return Ok(None);
    }
    let mut out = Vec::new();
    let mut as_it_was = true;
    for lp in loops {
        if runs_along_a_seam(raw, lp) {
            return Ok(None);
        }
        let (pieces, places) = loop_pieces(k, raw, lp, near)?;
        let whole = pieces.len();
        let (pieces, crossed) = cut_at_crossings(k, pieces, places, near)?;
        let cycles = simple_cycles(pieces)?;
        // the side the sheet's own face would give this loop
        let expected = sheet.outward_reversed == lp.is_outer;
        let mut kept = 0_usize;
        for cycle in cycles {
            let Some(outward_reversed) = turning_side(k, &sheet.surface, &cycle, raw.tolerance)?
            else {
                // it encloses nothing: a piece run along and back again
                as_it_was = false;
                continue;
            };
            kept += 1;
            as_it_was &= cycle.len() == whole && outward_reversed == expected;
            out.push(SignedLoop {
                curves: cycle.into_iter().map(|p| p.curve).collect(),
                outward_reversed,
            });
        }
        as_it_was &= kept == 1 && !crossed;
    }
    Ok((!as_it_was).then_some(out))
}

/// How near two points of a loop are one place: an S2 vertex and the end of an edge's curve at
/// it each lie within the tolerance of the true corner, and a crossing is found within it on
/// both curves, so two readings of one place are at most four tolerances apart.
fn place_tolerance(tol: f64) -> f64 {
    4.0 * tol
}

/// Whether `lp` runs along a seam of its surface, or uses an edge twice.
fn runs_along_a_seam(raw: &RawOffsetSurface, lp: &MitreLoop) -> bool {
    lp.edges.iter().enumerate().any(|(i, oe)| {
        raw.edges
            .get(oe.edge.0)
            .is_some_and(|e| e.kind == MitreKind::Seam)
            || lp
                .edges
                .iter()
                .skip(i + 1)
                .any(|other| other.edge == oe.edge)
    })
}

/// The index of `point` among `places`, one within `near` of it taken as it.
fn place_of(places: &mut Vec<Point3>, point: Point3, near: f64) -> usize {
    if let Some(i) = places.iter().position(|p| p.distance(point) <= near) {
        return i;
    }
    places.push(point);
    places.len() - 1
}

/// The edges of `lp` in order, each curve running along the loop, with the places they run
/// between. An edge no longer than `near` is no part of the walk (both its ends are one place).
fn loop_pieces(
    k: &Kernel,
    raw: &RawOffsetSurface,
    lp: &MitreLoop,
    near: f64,
) -> Result<(Vec<Piece>, Vec<Point3>)> {
    let mut pieces = Vec::new();
    let mut places = Vec::new();
    for oe in &lp.edges {
        let edge = raw.edges.get(oe.edge.0).ok_or_else(|| {
            failed(OffsetFailure::Defect {
                why: "sheet loop references out-of-range mitre edge",
            })
        })?;
        let (start, end) = edge.ends(oe.direction);
        let at = |v: super::super::mitres::MitreVertexId| {
            raw.vertices.get(v.0).map(|m| m.point).ok_or_else(|| {
                failed(OffsetFailure::Defect {
                    why: "sheet loop references out-of-range mitre vertex",
                })
            })
        };
        let (from, to) = (
            place_of(&mut places, at(start)?, near),
            place_of(&mut places, at(end)?, near),
        );
        let (curve, interval) = orient_trimmed_curve(
            k,
            edge.curve_3d.clone(),
            edge.interval,
            oe.direction == EdgeDirection::Reversed,
        )?;
        if from == to && start != end && is_short(k, &curve, &interval, near)? {
            continue;
        }
        pieces.push(Piece {
            curve,
            interval,
            from,
            to,
        });
    }
    Ok((pieces, places))
}

/// Whether `curve` stays within `near` of its start over `interval`, read at its quarters.
fn is_short(k: &Kernel, curve: &Curve, interval: &Extent1d, near: f64) -> Result<bool> {
    let start = curve.evaluate_point(k, interval.min())?;
    for s in [0.25, 0.5, 0.75, 1.0] {
        if curve
            .evaluate_point(k, interval.evaluate(s))?
            .distance(start)
            > near
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `pieces` cut where two of them cross (or one runs through an end of another), and whether any
/// was cut. The pieces keep their order along the loop.
fn cut_at_crossings(
    k: &Kernel,
    pieces: Vec<Piece>,
    mut places: Vec<Point3>,
    near: f64,
) -> Result<(Vec<Piece>, bool)> {
    let mut boxes = Vec::new();
    for p in &pieces {
        k.check_cancelled(OP)?;
        boxes.push(p.curve.certified_bounding_box(k, &p.interval)?);
    }
    let apart = |a: &Option<Extent3d>, b: &Option<Extent3d>| match (a, b) {
        (Some(a), Some(b)) => a.are_disjoint(b, near),
        _ => false,
    };
    // per piece, the parameters it is cut at with the place there
    let mut cuts: Vec<Vec<(f64, usize)>> = vec![Vec::new(); pieces.len()];
    for (i, (a, box_a)) in pieces.iter().zip(&boxes).enumerate() {
        for (j, (b, box_b)) in pieces.iter().zip(&boxes).enumerate().skip(i + 1) {
            k.check_cancelled(OP)?;
            if apart(box_a, box_b) {
                continue;
            }
            for (ta, tb) in crossings(k, a, b, near)? {
                let point = a.curve.evaluate_point(k, ta)?;
                let place = place_of(&mut places, point, near);
                if place != a.from && place != a.to {
                    if let Some(c) = cuts.get_mut(i) {
                        c.push((ta, place));
                    }
                }
                if place != b.from && place != b.to {
                    if let Some(c) = cuts.get_mut(j) {
                        c.push((tb, place));
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut cut_any = false;
    for (piece, mut at) in pieces.into_iter().zip(cuts) {
        if at.is_empty() {
            out.push(piece);
            continue;
        }
        cut_any = true;
        at.sort_by(|x, y| x.0.total_cmp(&y.0));
        at.dedup_by(|x, y| x.1 == y.1);
        let mut from = (piece.interval.min(), piece.from);
        for to in at.into_iter().chain([(piece.interval.max(), piece.to)]) {
            if to.1 == from.1 {
                continue;
            }
            let (curve, interval) = orient_trimmed_curve(
                k,
                piece.curve.clone(),
                Extent1d::from_min_max(from.0, to.0),
                false,
            )?;
            out.push(Piece {
                curve,
                interval,
                from: from.1,
                to: to.1,
            });
            from = to;
        }
    }
    Ok((out, cut_any))
}

/// Where the pieces `a` and `b` meet within `near`, by their parameters: in closed form for two
/// lines, which is every pair of a plane-faced sheet, by the curve intersection otherwise.
fn crossings(k: &Kernel, a: &Piece, b: &Piece, near: f64) -> Result<Vec<(f64, f64)>> {
    if matches!(a.curve.kind(), CurveKind::Line(_)) && matches!(b.curve.kind(), CurveKind::Line(_))
    {
        let ends = |p: &Piece| -> Result<(Point3, Point3)> {
            Ok((
                p.curve.evaluate_point(k, p.interval.min())?,
                p.curve.evaluate_point(k, p.interval.max())?,
            ))
        };
        let (a0, a1) = ends(a)?;
        let (b0, b1) = ends(b)?;
        return Ok(segments_meet(a0, a1, b0, b1, near)
            .into_iter()
            .map(|(s, t)| (a.interval.evaluate(s), b.interval.evaluate(t)))
            .collect());
    }
    curve_crossings(
        k,
        &a.curve,
        &a.interval,
        &b.curve,
        &b.interval,
        None,
        near / 4.0,
    )
}

/// Where the segments `a0 → a1` and `b0 → b1` pass within `near` of each other, as fractions of
/// each: their one crossing, or for two along one line the ends of each that lie on the other,
/// which bound the stretch they share (so that a stretch run along and back again is a cycle of
/// its own, one that encloses nothing).
fn segments_meet(a0: Point3, a1: Point3, b0: Point3, b1: Point3, near: f64) -> Vec<(f64, f64)> {
    let (u, v, w) = (a1 - a0, b1 - b0, a0 - b0);
    let (uu, vv, uv) = (u.dot(u), v.dot(v), u.dot(v));
    let (uw, vw) = (u.dot(w), v.dot(w));
    if uu <= near * near || vv <= near * near {
        return Vec::new();
    }
    let den = uu * vv - uv * uv;
    if den <= 1e-12 * uu * vv {
        // where `p` is along the segment `dir` from `o`, if it lies on it
        let along = |o: Point3, dir: Vec3, squared: f64, p: Point3| {
            let s = clamp_to((p - o).dot(dir) / squared, 0.0, 1.0);
            ((o + dir * s).distance(p) <= near).then_some(s)
        };
        let of_b = [(b0, 0.0), (b1, 1.0)].map(|(p, t)| along(a0, u, uu, p).map(|s| (s, t)));
        let of_a = [(a0, 0.0), (a1, 1.0)].map(|(p, s)| along(b0, v, vv, p).map(|t| (s, t)));
        return of_b.into_iter().chain(of_a).flatten().collect();
    }
    let (s, t) = ((uv * vw - uw * vv) / den, (uu * vw - uv * uw) / den);
    let (ms, mt) = (near / uu.sqrt(), near / vv.sqrt());
    if !(s >= -ms && s <= 1.0 + ms && t >= -mt && t <= 1.0 + mt) {
        return Vec::new();
    }
    let (s, t) = (clamp_to(s, 0.0, 1.0), clamp_to(t, 0.0, 1.0));
    if (a0 + u * s).distance(b0 + v * t) <= near {
        vec![(s, t)]
    } else {
        Vec::new()
    }
}

/// The closed walk `pieces` as simple cycles: each time it comes back to a place, the pieces
/// since it left that place are one.
///
/// # Errors
///
/// [`OffsetFailure::Defect`] for a walk that breaks off or does not close.
fn simple_cycles(pieces: Vec<Piece>) -> Result<Vec<Vec<Piece>>> {
    let open = || {
        failed(OffsetFailure::Defect {
            why: "a sheet's boundary loop does not close",
        })
    };
    let mut cycles = Vec::new();
    let mut path: Vec<Piece> = Vec::new();
    for piece in pieces {
        if path.last().is_some_and(|last| last.to != piece.from) {
            return Err(open());
        }
        let back_at = piece.to;
        path.push(piece);
        if let Some(since) = path.iter().position(|p| p.from == back_at) {
            cycles.push(path.iter().skip(since).cloned().collect());
            path.truncate(since);
        }
    }
    if path.is_empty() {
        Ok(cycles)
    } else {
        Err(open())
    }
}

/// Whether the side `cycle` turns about counter-clockwise is against `surface`'s natural normal,
/// or `None` where it encloses no area to the tolerance `tol`.
///
/// The side is that of the cycle's vector area (Newell's sum over its corners and edge middles)
/// against the surface's normals at those points, summed: exact on a plane, and right on a curved
/// sheet that turns by less than half a turn across the cycle.
fn turning_side(k: &Kernel, surface: &Surface, cycle: &[Piece], tol: f64) -> Result<Option<bool>> {
    let mut points = Vec::new();
    let mut length = 0.0_f64;
    for p in cycle {
        let straight = matches!(p.curve.kind(), CurveKind::Line(_));
        let at: &[f64] = if straight {
            &[0.0]
        } else {
            &[0.0, 0.25, 0.5, 0.75]
        };
        for &s in at {
            points.push(p.curve.evaluate_point(k, p.interval.evaluate(s))?);
        }
    }
    let Some(&origin) = points.first() else {
        return Ok(None);
    };
    let mut area = Vec3::ZERO;
    for (p, q) in points.iter().zip(points.iter().cycle().skip(1)) {
        area += (*p - origin).cross(*q - origin);
        length += p.distance(*q);
    }
    if area.length() <= 2.0 * tol * length {
        return Ok(None);
    }
    let mut normal = Vec3::ZERO;
    if matches!(surface.kind(), SurfaceKind::Plane(_)) {
        normal = surface_natural_normal_at(k, surface, origin, None, tol)?;
    } else {
        for &p in &points {
            normal += surface_natural_normal_at(k, surface, p, None, tol)?;
        }
    }
    Ok(Some(normal.dot(area) < 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcore_kernel::curve::line::Line;

    /// The closed walk through `points` as straight pieces, its places the points themselves.
    fn walk(points: &[(f64, f64)]) -> (Vec<Piece>, Vec<Point3>) {
        let mut places = Vec::new();
        let at: Vec<Point3> = points
            .iter()
            .map(|&(x, y)| Point3::new(x, y, 0.0))
            .collect();
        let pieces = at
            .iter()
            .zip(at.iter().cycle().skip(1))
            .map(|(&a, &b)| {
                let curve = Curve::from(Line::from_points(a, b, 3));
                let interval = curve.natural_interval();
                Piece {
                    curve,
                    interval,
                    from: place_of(&mut places, a, 1e-6),
                    to: place_of(&mut places, b, 1e-6),
                }
            })
            .collect();
        (pieces, places)
    }

    /// Twice the signed area of a cycle of straight pieces in z = 0.
    fn area(k: &Kernel, cycle: &[Piece]) -> f64 {
        cycle
            .iter()
            .map(|p| {
                let a = p.curve.evaluate_point(k, p.interval.min()).unwrap();
                let b = p.curve.evaluate_point(k, p.interval.max()).unwrap();
                a.x * b.y - a.y * b.x
            })
            .sum()
    }

    /// The step wall of an edge 6 long whose offset has turned over: (0, 0), (6, 0), then up the
    /// ruling to (2, 4), along the turned rail to (4, 4) and down the other ruling. The rulings
    /// (x = 4 y / 4 = y and x = 6 - y) cross at (3, 3): below it the triangle of base 6 and
    /// height 3 turns one way (twice its area 18), above it the one of base 2 and height 1 the
    /// other (−2), and together they are the walk's own 16.
    #[test]
    fn a_bow_tie_is_two_loops_turning_opposite_ways() {
        let k = Kernel::default();
        let (pieces, places) = walk(&[(0.0, 0.0), (6.0, 0.0), (2.0, 4.0), (4.0, 4.0)]);
        let (cut, crossed) = cut_at_crossings(&k, pieces, places, 1e-6).unwrap();
        assert!(crossed);
        let mut areas: Vec<f64> = simple_cycles(cut)
            .unwrap()
            .iter()
            .map(|c| area(&k, c))
            .collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas.len(), 2, "{areas:?}");
        assert!(
            (areas[0] + 2.0).abs() < 1e-12 && (areas[1] - 18.0).abs() < 1e-12,
            "{areas:?}"
        );
    }

    /// A pentagon whose short corner edge has turned over: the 10 × 10 square with its corner at
    /// (10, 10) left as a loop of its own beside it, clockwise. The square turns once (200), the
    /// corner triangle of legs 1 the other way (−1).
    #[test]
    fn a_corner_turned_over_is_cut_off_its_face() {
        let k = Kernel::default();
        let (pieces, places) = walk(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 11.0),
            (11.0, 10.0),
            (0.0, 10.0),
        ]);
        let (cut, crossed) = cut_at_crossings(&k, pieces, places, 1e-6).unwrap();
        assert!(crossed);
        let mut areas: Vec<f64> = simple_cycles(cut)
            .unwrap()
            .iter()
            .map(|c| area(&k, c))
            .collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas.len(), 2, "{areas:?}");
        assert!(
            (areas[0] + 1.0).abs() < 1e-12 && (areas[1] - 200.0).abs() < 1e-12,
            "{areas:?}"
        );
    }

    /// A 40 × 39 rectangle whose bottom edge runs past the middle, back over 22 → 18 and on, as a
    /// plate's does at a tab square to it that has closed over: the stretch run back is cut out
    /// as a cycle that encloses nothing, and the rectangle is left (twice its area 3120).
    #[test]
    fn a_stretch_run_along_and_back_leaves_the_loop() {
        let k = Kernel::default();
        let (pieces, places) = walk(&[
            (0.0, 0.0),
            (22.0, 0.0),
            (18.0, 0.0),
            (40.0, 0.0),
            (40.0, 39.0),
            (0.0, 39.0),
        ]);
        let (cut, crossed) = cut_at_crossings(&k, pieces, places, 1e-6).unwrap();
        assert!(crossed);
        let mut areas: Vec<f64> = simple_cycles(cut)
            .unwrap()
            .iter()
            .map(|c| area(&k, c))
            .collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas.len(), 2, "{areas:?}");
        assert!(
            areas[0].abs() < 1e-12 && (areas[1] - 3120.0).abs() < 1e-9,
            "{areas:?}"
        );
    }

    /// A simple walk is one cycle of all its pieces, uncut; a broken one is a defect.
    #[test]
    fn a_simple_loop_stays_whole_and_a_broken_one_is_refused() {
        let k = Kernel::default();
        let (pieces, places) = walk(&[(0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (0.0, 2.0)]);
        let (cut, crossed) = cut_at_crossings(&k, pieces, places, 1e-6).unwrap();
        assert!(!crossed);
        let cycles = simple_cycles(cut.clone()).unwrap();
        assert_eq!(cycles.iter().map(Vec::len).collect::<Vec<_>>(), [4]);
        let broken: Vec<Piece> = cut.into_iter().take(3).collect();
        assert!(simple_cycles(broken).is_err());
    }
}

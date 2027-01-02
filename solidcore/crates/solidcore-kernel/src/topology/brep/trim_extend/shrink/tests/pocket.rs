//! An edge pulled back onto a side that runs back along it, one curve with a part of it off the
//! moved edge between two of the points it is read at ([`LOOKED_AT`]): what lies behind a part that
//! goes out past the moved edge would be lost with the side. And one that runs along the moved edge
//! first and then goes past it: met at the corner it comes from, it would run back over the moved edge.

use super::*;
use crate::curve::hermite_curve::HermiteCurve;
use crate::nurbs::b_spline_curve::BSplineCurve;
use crate::topology::brep::trim_extend::shrink::along::{left_over, stays_near, Held};

/// The cubic B-spline of these knots on z = 0 from (20, 10) to (10, 10) or, `side` -1, its mirror
/// image in x = 0: x = 20 - 10t, and y = 10 but for the points `up`, by so much.
fn back(knots: &[f64], up: &[(usize, f64)], side: f64) -> Curve {
    back_from(20.0, knots, up, side)
}

/// The same from (`x`, 10): x = `x` - (`x` - 10) t (its points' x at the means of their three inner
/// knots).
fn back_from(x: f64, knots: &[f64], up: &[(usize, f64)], side: f64) -> Curve {
    let count = knots.len() - 4;
    let points: Vec<CPoint> = (0..count)
        .map(|i| {
            let mean = (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0;
            let y = up.iter().find(|(j, _)| *j == i).map_or(0.0, |(_, h)| *h);
            CPoint {
                x: side * (x - (x - 10.0) * mean),
                y: 10.0 + y,
                z: 0.0,
                w: 1.0,
            }
        })
        .collect();
    Curve::from(BSplineCurve::from_data(3, count - 1, knots.len() - 1, 3, &points, knots).unwrap())
}

/// `c` run from its other end.
fn turned(k: &Kernel, mut c: Curve) -> Curve {
    let ivl = c.natural_interval();
    c.reverse_parameterization(k, &ivl).unwrap();
    c
}

/// Knots with one cubic basis function, the fifth, over t from 1/2 to 3/4 alone: its integral is a
/// quarter of that, 1/16, its greatest value 2/3.
const BETWEEN: [f64; 13] = [
    0.0, 0.0, 0.0, 0.0, 0.5, 0.5625, 0.625, 0.6875, 0.75, 1.0, 1.0, 1.0, 1.0,
];

/// The L of [`l_sheet`] (20 by 10 and a column 10 by 10 on it), its edge from (20, 10) to the inner
/// corner the curve `top`, which ends at (10, `y`); or its mirror image.
fn l_under(k: &mut Kernel, top: Curve, y: f64, side: f64) -> (Brep, FaceId) {
    let line = |p: [f64; 2], q: [f64; 2]| flat([side * p[0], p[1]], [side * q[0], q[1]]);
    let outline = vec![
        line([0.0, 0.0], [20.0, 0.0]),
        line([20.0, 0.0], [20.0, 10.0]),
        top,
        line([10.0, y], [10.0, 20.0]),
        line([10.0, 20.0], [0.0, 20.0]),
        line([0.0, 20.0], [0.0, 0.0]),
    ];
    holed(k, outline, vec![])
}

/// How the side from (20, 10) (times `side`, the x) leaves that corner when the edge y = 0 of this sheet
/// is moved up 10 onto it, and the side; or `other` in its place, a curve run from that corner.
fn leaving(
    k: &mut Kernel,
    (b, f): &(Brep, FaceId),
    side: f64,
    other: Option<Curve>,
) -> (Result<Leaves>, Use) {
    let surf = b.face(*f).unwrap().surface.clone().unwrap();
    let dom = surf.natural_uv_domain_with_nurb(k).unwrap();
    let up = fp2::upward_faceuse(b, *f).unwrap().unwrap();
    let same = b.faceuse(up).unwrap().orientation == OrientType::Same;
    let g = Ground {
        surf: surf.clone(),
        dom,
        on: surf,
        on_dom: dom,
        plane: true,
        left: winds_left(k, b, *f, same).unwrap(),
        way: Way::IntoFace,
        distance: 10.0,
        size: 200.0,
        tol: b.tolerance(),
        proof: Proof::Now,
    };
    let uses = loops_of(k, b, *f).unwrap().remove(0);
    let n = uses.len();
    let foot = edge_at(k, b, [side * 5.0, 0.0, 0.0]);
    let passed = edge_at(k, b, [side * 20.0, 5.0, 0.0]);
    let i = uses.iter().position(|u| u.edge == foot).unwrap();
    // the loop comes to the corner from the moved edge's end, or its start
    let at = usize::from(uses[(i + 1) % n].edge == passed);
    let (last, u) = if at == 1 {
        (i + 1, i + 2)
    } else {
        (i + n - 1, i + n - 2)
    };
    let (last, mut u) = (&uses[last % n], uses[u % n].clone());
    assert_eq!(last.edge, passed);
    if let Some(curve) = other {
        u.interval = curve.natural_interval();
        u.same = at == 1;
        u.curve = curve;
    }
    let m = moved_edge(k, &g, &uses[i]).unwrap();
    let w = Point3::new(side * 20.0, 10.0, 0.0);
    let foot = nearest_on(k, &m, at, None, w, g.tol).unwrap().unwrap();
    let how = leaves_from(k, &g, (last, &u), (&m, at, None), (w, &foot));
    (how, u)
}

/// The L with a pocket over y = 10 from x = 15 to 12.5, 2 high at most: 10 * 3 / 16 = 1.875 more. The
/// side y = 0 pulled back 9 leaves it all, 120 + 1.875. By 10 it lies on the line the pocket stands on, and
/// the pocket would hang at the column by nothing: refused, the longest 10, and so past the pocket.
#[test]
fn a_pocket_between_the_points_read_is_not_lost() {
    let mut k = Kernel::default();
    for side in [1.0, -1.0] {
        let s = l_under(&mut k, back(&BETWEEN, &[(4, 3.0)], side), 10.0, side);
        let at = [[side * 5.0, 0.0]];
        let a = moved(&mut k, &s, &at, -9.0).0;
        assert!((a - 121.875).abs() < 1e-6, "{side}: {a}");
        for d in [10.0, 12.5] {
            let (why, l) = refused(&mut k, &s, &at, -d);
            assert_eq!(why, ExtendRefusal::PastFarSide, "{side} by {d}");
            assert!(just_short(l, 10.0, d), "{side} by {d}: {l:?}");
        }
    }
}

/// The same side as a spline that lies on y = 10: exactly; up to 0.8 of the sheet's tolerance over it
/// (its point 1.2 over, so not straight by its points); and with the pocket turned down, a bite out of
/// the foot, 2 deep. Pulled back 10 the foot goes with it: the column, 100.
#[test]
fn a_spline_side_along_the_moved_edge_goes_with_the_foot() {
    let mut k = Kernel::default();
    let tol = square(&mut k).0.tolerance();
    for side in [1.0, -1.0] {
        for up in [0.0, 1.2 * tol, -3.0] {
            let s = l_under(&mut k, back(&BETWEEN, &[(4, up)], side), 10.0, side);
            let (a, added) = moved(&mut k, &s, &[[side * 5.0, 0.0]], -10.0);
            assert!((a - 100.0).abs() < 1e-6, "{side} {up}: {a}");
            assert_eq!(added, 0, "{side} {up}");
        }
    }
}

/// The side runs back along y = 10 to t = 7/16, dips under it and rises to (10, 12): at t = 1/2, the
/// first point read off the line, it is down. A pocket over y = 10 from t = 1/4 to 7/16, before that
/// point, would be lost with the foot when y = 0 is pulled back 10: refused, and for that pocket, not
/// for what the moved edge would cross farther on.
#[test]
fn a_pocket_before_the_first_point_off_the_line_is_not_lost() {
    let mut k = Kernel::default();
    let knots = [
        0.0, 0.0, 0.0, 0.0, 0.25, 0.296_875, 0.343_75, 0.390_625, 0.4375, 0.7, 1.0, 1.0, 1.0, 1.0,
    ];
    for side in [1.0, -1.0] {
        let top = back(&knots, &[(4, 3.0), (8, -3.0), (9, 2.0)], side);
        let s = l_under(&mut k, top, 12.0, side);
        let (how, _) = leaving(&mut k, &s, side, None);
        assert_eq!(how.unwrap(), Leaves::Closed, "{side}");
        let (why, _) = refused(&mut k, &s, &[[side * 5.0, 0.0]], -10.0);
        assert_eq!(why, ExtendRefusal::PastFarSide, "{side}");
    }
}

/// The side runs back along y = 10 to t = 0.46, x = 15.4, and rises from there to (10, 12),
/// 2 ((t - 0.46) / 0.54)^3 over the line: 2 (5.4) / 4 = 2.7 lies under it. Pulled back 9, 20 + 100 + 2.7 is
/// left. By 10, y = 0 reaches it, a far side: met at (20, 10) it would be run back over to x = 15.4.
/// Refused, the longest 10, whichever way the side's curve runs; and with a bump on the way 0.8 of
/// the tolerance high, from x = 17.9 to 17.5.
#[test]
fn a_side_that_leaves_the_moved_edge_after_a_stretch_is_a_far_side() {
    let mut k = Kernel::default();
    let plain = vec![0.0, 0.0, 0.0, 0.0, 0.46, 1.0, 1.0, 1.0, 1.0];
    let bump = vec![
        0.0, 0.0, 0.0, 0.0, 0.21, 0.22, 0.23, 0.24, 0.25, 0.46, 1.0, 1.0, 1.0, 1.0,
    ];
    for (knots, up) in [(plain, vec![(4, 2.0)]), (bump, vec![(4, 1.2e-5), (9, 2.0)])] {
        for (side, run_back) in [(1.0, false), (1.0, true), (-1.0, false), (-1.0, true)] {
            let mut top = back(&knots, &up, side);
            if run_back {
                top = turned(&k, top);
            }
            let s = l_under(&mut k, top, 12.0, side);
            let at = [[side * 5.0, 0.0]];
            let a = moved(&mut k, &s, &at, -9.0).0;
            assert!((a - 122.7).abs() < 1e-5, "{up:?} {side} {run_back}: {a}");
            let (why, l) = refused(&mut k, &s, &at, -10.0);
            assert_eq!(why, ExtendRefusal::PastFarSide, "{up:?} {side} {run_back}");
            assert!(just_short(l, 10.0, 10.0), "{up:?} {side} {run_back}: {l:?}");
        }
    }
}

/// The side bends away from (20, 10) itself, 2 t^3 over y = 10: y = 0 pulled back 10 meets it there, and
/// 100 + 2 (10) / 4 = 105 is left, out to x = 20. In one span, and with knots at 0.005 and 0.01, before it
/// is off the line by the tolerance (at t = 0.017).
#[test]
fn a_side_that_bends_away_from_the_corner_itself_is_met_there() {
    let mut k = Kernel::default();
    for inner in [vec![], vec![0.005, 0.01, 0.5]] {
        let knots = [vec![0.0; 4], inner, vec![1.0; 4]].concat();
        let up: Vec<(usize, f64)> = (0..knots.len() - 4)
            .map(|i| (i, 2.0 * knots[i + 1] * knots[i + 2] * knots[i + 3]))
            .collect();
        for (side, run_back) in [(1.0, false), (1.0, true), (-1.0, false), (-1.0, true)] {
            let mut top = back(&knots, &up, side);
            if run_back {
                top = turned(&k, top);
            }
            let (b, f) = l_under(&mut k, top, 12.0, side);
            let e = edge_at(&k, &b, [side * 5.0, 0.0, 0.0]);
            let mut out = shrink_trim(&mut k, &b, f, &[e], 10.0).unwrap();
            let a = area(&k, &mut out.brep, out.face);
            assert!((a - 105.0).abs() < 1e-5, "{side} {run_back}: {a}");
            let r = bounds(&out.brep);
            let far = if side > 0.0 { r[2] } else { -r[0] };
            assert!((far - 20.0).abs() < 1e-9, "{side} {run_back}: {far}");
        }
    }
}

/// The L's inner corner filleted by radius r, its column 10 wide and 10 higher than the fillet: y = 0
/// pulled back 10 lies on the inner side and meets the fillet where that starts, at x = 10 + r, tangent to
/// it. The fillet is within the tolerance of the line for sqrt(2e-5 r) from there, 0.14 for r = 1000,
/// and no stretch along it: 10 (r + 10) + r^2 (1 - pi/4) is left, out to that corner.
#[test]
fn a_fillet_that_starts_on_the_moved_edge_is_met_at_its_start() {
    let mut k = Kernel::default();
    for r in [1.0, 1000.0] {
        for (side, run_back) in [(1.0, false), (1.0, true), (-1.0, false), (-1.0, true)] {
            let (x, y) = (10.0 + r, 20.0 + r);
            let line = |p: [f64; 2], q: [f64; 2]| flat([side * p[0], p[1]], [side * q[0], q[1]]);
            let from = if side > 0.0 { 180.0 } else { 270.0 };
            let mut round = arc(side * x, x, r, from, from + 90.0);
            if run_back {
                round = turned(&k, round);
            }
            let outline = vec![
                line([0.0, 0.0], [x + 9.0, 0.0]),
                line([x + 9.0, 0.0], [x + 9.0, 10.0]),
                line([x + 9.0, 10.0], [x, 10.0]),
                round,
                line([10.0, x], [10.0, y]),
                line([10.0, y], [0.0, y]),
                line([0.0, y], [0.0, 0.0]),
            ];
            let (b, f) = holed(&mut k, outline, vec![]);
            let e = edge_at(&k, &b, [side * 5.0, 0.0, 0.0]);
            let mut out = shrink_trim(&mut k, &b, f, &[e], 10.0).unwrap();
            let at = bounds(&out.brep);
            let far = if side > 0.0 { at[2] } else { -at[0] };
            assert!((far - x).abs() < 1e-9, "{r} {side} {run_back}: {far}");
            let want = 10.0 * x + r * r * (1.0 - PI / 4.0);
            let a = area(&k, &mut out.brep, out.face);
            assert!((a - want).abs() < 1e-8 * want, "{r} {side} {run_back}: {a}");
        }
    }
}

/// The same side with a pocket over the line from t = 0.26 to 0.34 (x = 17.4 to 16.6), 2 high: 10 (3)
/// (0.08) / 4 = 0.6. It is on the line at t = 1/16, 1/8 and 1/4, and past it at 1/2, the next point read.
/// Pulled back 9, 20 + 100 + 0.6 + 2.7 is left; by 10 the pocket would hang on by nothing: refused,
/// the longest 10.
#[test]
fn a_side_that_leaves_the_moved_edge_and_comes_back_is_refused() {
    let mut k = Kernel::default();
    let knots = [
        0.0, 0.0, 0.0, 0.0, 0.26, 0.28, 0.30, 0.32, 0.34, 0.46, 1.0, 1.0, 1.0, 1.0,
    ];
    for side in [1.0, -1.0] {
        for run_back in [false, true] {
            let mut top = back(&knots, &[(4, 3.0), (9, 2.0)], side);
            if run_back {
                top = turned(&k, top);
            }
            let s = l_under(&mut k, top, 12.0, side);
            let at = [[side * 5.0, 0.0]];
            let a = moved(&mut k, &s, &at, -9.0).0;
            assert!((a - 123.3).abs() < 1e-6, "{side} {run_back}: {a}");
            let (why, l) = refused(&mut k, &s, &at, -10.0);
            assert_eq!(why, ExtendRefusal::PastFarSide, "{side} {run_back}");
            assert!(just_short(l, 10.0, 10.0), "{side} {run_back}: {l:?}");
        }
    }
}

/// The side runs back along y = 10 to t = 0.26, dips 2 under it up to t = 0.7, x = 13, and rises from
/// there to (10, 12), 2 (3) / 4 = 1.5 under it. At t = 1/2, the first point read off the line, it is
/// under it. Pulled back 10, y = 0 meets it where it comes up: 101.5. With the dip over at t = 0.42 it is
/// past the line at that point: a far side.
#[test]
fn a_side_that_dips_into_the_foot_first_is_met_past_the_dip_or_refused() {
    let mut k = Kernel::default();
    let long = [
        0.0, 0.0, 0.0, 0.0, 0.26, 0.37, 0.48, 0.59, 0.70, 1.0, 1.0, 1.0, 1.0,
    ];
    let short = [
        0.0, 0.0, 0.0, 0.0, 0.26, 0.30, 0.34, 0.38, 0.42, 1.0, 1.0, 1.0, 1.0,
    ];
    for (side, run_back) in [(1.0, false), (1.0, true), (-1.0, false), (-1.0, true)] {
        let mut sheet = |knots: &[f64]| {
            let mut top = back(knots, &[(4, -3.0), (8, 2.0)], side);
            if run_back {
                top = turned(&k, top);
            }
            l_under(&mut k, top, 12.0, side)
        };
        let (long, short) = (sheet(&long), sheet(&short));
        let at = [[side * 5.0, 0.0]];
        let (a, added) = moved(&mut k, &long, &at, -10.0);
        assert!((a - 101.5).abs() < 1e-5, "{side} {run_back}: {a}");
        assert_eq!(added, 0);
        let (why, _) = refused(&mut k, &short, &at, -10.0);
        assert_eq!(why, ExtendRefusal::PastFarSide, "{side} {run_back}");
    }
}

/// A side that leaves the corner (30, 10) into the foot, dips 1 under y = 10 to x = 25, goes 2 over it
/// to x = 20 and lies on it from there to (10, 10); the foot's own side runs from (20, 0) to
/// (30, 10). Moved up 10, the end of y = 0 is (20, 10), on that side, and is taken for where the two
/// meet: they met at x = 25, and the pocket between would be lost. Refused.
#[test]
fn a_side_met_past_a_pocket_from_a_corner_on_the_moved_edge_is_refused() {
    let mut k = Kernel::default();
    let mut knots = vec![0.0; 4];
    knots.extend((1..=8).map(|i| f64::from(i) / 16.0));
    knots.extend([1.0; 4]);
    for side in [1.0, -1.0] {
        let line = |p: [f64; 2], q: [f64; 2]| flat([side * p[0], p[1]], [side * q[0], q[1]]);
        let outline = vec![
            line([0.0, 0.0], [20.0, 0.0]),
            line([20.0, 0.0], [30.0, 10.0]),
            back_from(30.0, &knots, &[(3, -1.5), (7, 3.0)], side),
            line([10.0, 10.0], [10.0, 20.0]),
            line([10.0, 20.0], [0.0, 20.0]),
            line([0.0, 20.0], [0.0, 0.0]),
        ];
        let s = holed(&mut k, outline, vec![]);
        let why = unsupported_at(&mut k, &s, [side * 5.0, 0.0], 10.0);
        assert_eq!(why, NOT_MET, "{side}");
    }
}

/// The pocket of [`BETWEEN`] stands 2 over y = 10 between t = 1/2 and 3/4: short of it the curve stays
/// within 1e-5 of the line, and all of it within 2.1.
#[test]
fn a_curve_stays_near_another_up_to_a_pocket() {
    let k = Kernel::default();
    let c = back(&BETWEEN, &[(4, 3.0)], 1.0);
    let on = flat([0.0, 10.0], [40.0, 10.0]);
    for (way, reach, want) in [
        ([0.0, 0.5], 1e-5, true),
        ([1.0, 0.75], 1e-5, true),
        ([0.0, 1.0], 1e-5, false),
        ([1.0, 0.0], 1.5, false),
        ([1.0, 0.0], 2.1, true),
    ] {
        let got = stays_near(&k, &c, way, &on, reach).unwrap();
        assert_eq!(got, want, "{way:?} {reach}");
    }
}

/// A piece of a curve that starts one rounding before one of its knots, here 1/2, has the bound of the
/// piece from the knot on. So the arc z = 7 of the half cylinder is told to stay near the bottom arc
/// pulled back 7: a fitted curve, with knots where the arc is halved.
#[test]
fn a_piece_from_a_rounding_before_a_knot_has_a_bound() {
    let mut k = Kernel::default();
    let c = back(
        &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0],
        &[(2, 1.0)],
        1.0,
    );
    let held = Held::of(&k, &c).unwrap();
    let from = held.piece(0.5, 0.75).unwrap();
    assert!(from.is_some());
    assert_eq!(held.piece(0.5_f64.next_down(), 0.75).unwrap(), from);

    let (b, f) = half_cylinder_face(&mut k);
    let e = edge_at(&k, &b, [0.0, 10.0, 0.0]);
    let out = shrink_trim(&mut k, &b, f, &[e], 7.0).unwrap();
    let round = edge_at(&k, &out.brep, [0.0, 10.0, 7.0]);
    let edge = out.brep.edge(round).unwrap();
    let moved = edge.curve.as_ref().unwrap().copy(&k).unwrap();
    let arc = arc_at(7.0, 10.0);
    let ivl = arc.natural_interval();
    assert!(stays_near(&k, &arc, [ivl.min(), ivl.max()], &moved, 1e-5).unwrap());
}

/// A side of a kind without a hull, which nothing is proved of: at (20 - 10s, 10 + h (3s^2 - 2s^3)).
/// For h = 2 and -2 it is 0.022 off the line at the first point read: kept or passed by that, from the
/// corner. For h = 5e-4 and -5e-4 it is 6e-6 off there, within the tolerance, and 2e-5 at the next: past
/// the line it bends away from the corner, and is kept; under it, that no pocket comes before can't
/// be told.
#[test]
fn a_side_without_a_hull_is_told_by_the_first_point_read_or_not_at_all() {
    let mut k = Kernel::default();
    for side in [1.0, -1.0] {
        let s = l_under(&mut k, back(&BETWEEN, &[], side), 10.0, side);
        for (h, want) in [
            (2.0, Some(Leaves::Kept)),
            (-2.0, Some(Leaves::Passed(0.0))),
            (5e-4, Some(Leaves::Kept)),
            (-5e-4, None),
        ] {
            let along = Vec3::new(-10.0 * side, 0.0, 0.0);
            let c = Curve::from(HermiteCurve::new(
                Point3::new(side * 20.0, 10.0, 0.0),
                along,
                Point3::new(side * 10.0, 10.0 + h, 0.0),
                along,
                3,
            ));
            assert!(!has_hull(&c));
            match (leaving(&mut k, &s, side, Some(c)).0, want) {
                (Ok(got), Some(want)) => assert_eq!(got, want, "{side} {h}"),
                (Err(SolidError::Unsupported { reason, .. }), None) => {
                    assert!(reason.contains("no line, conic or spline"), "{reason}");
                }
                (got, _) => panic!("{side} {h}: {got:?}"),
            }
        }
    }
}

/// A curved L: the ring from radius 10 to 20 over the first quarter turn, and a column on its inside,
/// from radius 5 to 10, over the second half of it. `inner` is the ring's inside from (10, 0) to 45
/// degrees.
fn round_l(k: &mut Kernel, inner: Curve) -> (Brep, FaceId) {
    let c = det::cos(PI / 4.0);
    let outline = vec![
        arc(0.0, 0.0, 20.0, 0.0, 90.0),
        flat([0.0, 20.0], [0.0, 5.0]),
        arc(0.0, 0.0, 5.0, 45.0, 90.0),
        flat([5.0 * c, 5.0 * c], [10.0 * c, 10.0 * c]),
        inner,
        flat([10.0, 0.0], [20.0, 0.0]),
    ];
    holed(k, outline, vec![])
}

/// The arc of radius 10 from 0 to 45 degrees in one cubic B-spline, exact from t = 0 to 1/2 (half of
/// it) and from 3/4 to 1 (the last quarter). Between them a cubic with the arc's ends and tangents, its
/// inner points `reach` along those: its middle lies at radius 10 cos(a) + 0.75 `reach` sin(a),
/// a = 5.625 degrees; `None` for the arc there too.
fn round_back(reach: Option<f64>) -> Curve {
    let turn = PI / 180.0;
    let on = |deg: f64, r: f64| (r * det::cos(deg * turn), r * det::sin(deg * turn));
    // the arc from `a` to `z` degrees: a rational quadratic, raised to a cubic
    let arc = |a: f64, z: f64| {
        let w = det::cos(0.5 * (z - a) * turn);
        let ((x0, y0), (x2, y2)) = (on(a, 10.0), on(z, 10.0));
        // (the tangents' corner, at radius 10 / w, times its weight w)
        let (x1, y1) = on(0.5 * (a + z), 10.0);
        let raised = |x: f64, y: f64| CPoint {
            x: (x + 2.0 * x1) / 3.0,
            y: (y + 2.0 * y1) / 3.0,
            z: 0.0,
            w: (1.0 + 2.0 * w) / 3.0,
        };
        [raised(x0, y0), raised(x2, y2)]
    };
    let end = |deg: f64| {
        let (x, y) = on(deg, 10.0);
        CPoint {
            x,
            y,
            z: 0.0,
            w: 1.0,
        }
    };
    // from `deg` on the arc `by` along its tangent
    let beside = |deg: f64, by: f64| {
        let ((x, y), (c, s)) = (on(deg, 10.0), on(deg, by));
        CPoint {
            x: x - s,
            y: y + c,
            z: 0.0,
            w: 1.0,
        }
    };
    let mut points = vec![end(0.0)];
    points.extend(arc(0.0, 22.5));
    points.push(end(22.5));
    points.extend(reach.map_or_else(
        || arc(22.5, 33.75),
        |by| [beside(22.5, by), beside(33.75, -by)],
    ));
    points.push(end(33.75));
    points.extend(arc(33.75, 45.0));
    points.push(end(45.0));
    let knots = [
        0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.75, 0.75, 0.75, 1.0, 1.0, 1.0, 1.0,
    ];
    Curve::from(
        BSplineCurve::from_data(3, points.len() - 1, knots.len() - 1, 3, &points, &knots).unwrap(),
    )
}

/// The curved L's outer arc pulled back 10 lies on the ring's inside, an arc or that arc as a spline:
/// the ring goes, the column is left, (100 - 25) pi / 8. With the inside 0.033 further in between 1/2
/// and 3/4 of the way the ring's pocket there would be lost: refused, the longest 10. Further out there
/// by 0.062, a dip into the ring, nothing is lost: the column again.
#[test]
fn a_curved_side_along_the_moved_edge_is_proved_along_it() {
    let mut k = Kernel::default();
    let c = 20.0 * det::cos(PI / 4.0);
    let at = [[c, c]];
    for inner in [
        arc(0.0, 0.0, 10.0, 0.0, 45.0),
        round_back(None),
        round_back(Some(1.5)),
    ] {
        let s = round_l(&mut k, inner);
        let (a, added) = moved(&mut k, &s, &at, -10.0);
        assert!((a - 75.0 * PI / 8.0).abs() < 1e-5, "{a}");
        assert_eq!(added, 0);
    }
    let s = round_l(&mut k, round_back(Some(0.2)));
    let (why, l) = refused(&mut k, &s, &at, -10.0);
    assert_eq!(why, ExtendRefusal::PastFarSide);
    assert!(l.is_some_and(|l| l > 9.99 && l < 10.0 + 1e-9), "{l:?}");
}

/// A point 5e-7 past the end of an arc, as the corner of an edge that ends there by a fitted curve can
/// lie, has that end for its foot: the drop's foot is kept within the arc, and held against the arc it
/// lies that far from it.
#[test]
fn a_point_just_past_an_end_is_held_against_the_end() {
    use crate::curve::proximity::foot_on;
    let k = Kernel::default();
    let on = arc(0.0, 0.0, 10.0, 0.0, 45.0);
    let (end, c) = (on.natural_interval().max(), det::cos(PI / 4.0));
    let p = Point3::new(10.0 * c, 10.0 * c, 0.0) + Vec3::new(-c, c, 0.0) * 5e-7;
    let dropped = foot_on(&k, &on, &on.natural_interval(), p).unwrap();
    let held = Held::of(&k, &on).unwrap().foot(p).unwrap();
    for (t, d) in [dropped.unwrap(), held] {
        assert!(t == end && (d - 5e-7).abs() < 1e-12, "{t} {d}");
    }
}

/// An arc and the same as a spline are one by the closed bounds, but for the two ends left to the
/// pieces, however long they are. With a dip out of it the spline is not past the arc, and with a part
/// in toward the centre it is, followed either way.
#[test]
fn an_arc_is_held_against_a_spline_of_it_by_the_closed_bounds() {
    let k = Kernel::default();
    let on = arc(0.0, 0.0, 10.0, 0.0, 45.0);
    let left = left_over(&k, &round_back(None), [0.0, 1.0], &on, 1e-6).unwrap();
    let long: f64 = left.iter().map(|([a, z], _)| z - a).sum();
    assert!(long < 0.002, "{left:?}");
    let beside = |p: Point3| {
        let r = (p.x * p.x + p.y * p.y).sqrt();
        Ok(Some(On {
            distance: (r - 10.0).abs(),
            past: r < 10.0,
            step: -p / r,
        }))
    };
    for (reach, want) in [(None, false), (Some(1.5), false), (Some(0.2), true)] {
        let c = round_back(reach);
        for way in [[0.0, 1.0], [1.0, 0.0]] {
            let got = goes_past(&k, &c, way, &[&on], &beside, 1e-6).unwrap();
            assert_eq!(got, want, "{reach:?} {way:?}");
        }
    }
}

/// An edge that takes more pieces than it is allowed is refused for that, not for rounding.
#[test]
fn an_edge_of_too_many_pieces_is_refused_as_that() {
    use crate::topology::brep::trim_extend::shrink::heights::{halves, MAX_HALVINGS};
    let why = |depth: usize, taken: usize| match halves(([0.0, 1.0], depth), taken, 9) {
        Err(SolidError::Unsupported { reason, .. }) => reason,
        other => panic!("{other:?}"),
    };
    assert!(why(3, 9).contains("too long"));
    assert!(why(MAX_HALVINGS, 3).contains("rounding"));
    assert!(halves(([0.0, 1.0], 3), 3, 9).is_ok());
}

/// The curved L with its inside on the arc of radius 10 to 22.5 degrees only, and from there in one
/// cubic from that arc's tangent to radius 8 at 45 degrees, at right angles to the column's side: a far
/// side for the outer arc, which reaches it at 10.
#[test]
fn a_curved_side_that_leaves_the_moved_edge_after_a_stretch_is_a_far_side() {
    let mut k = Kernel::default();
    let on = |deg: f64, r: f64, by: f64| {
        let (c, s) = (det::cos(deg * PI / 180.0), det::sin(deg * PI / 180.0));
        [r * c - by * s, r * s + by * c]
    };
    let w = det::cos(PI / 16.0);
    let corner = on(11.25, 10.0, 0.0);
    // (the arc's rational quadratic raised to a cubic, as in [`round_back`])
    let raised = |p: [f64; 2]| {
        let of = (1.0 + 2.0 * w) / 3.0;
        ([0, 1].map(|i| (p[i] + 2.0 * corner[i]) / (3.0 * of)), of)
    };
    let (first, half) = (on(0.0, 10.0, 0.0), on(22.5, 10.0, 0.0));
    let (p1, p2) = (on(22.5, 10.0, 1.2), on(45.0, 8.0, -1.2));
    let p3 = on(45.0, 8.0, 0.0);
    let net: Vec<CPoint> = [
        (first, 1.0),
        raised(first),
        raised(half),
        (half, 1.0),
        (p1, 1.0),
        (p2, 1.0),
        (p3, 1.0),
    ]
    .map(|(p, w)| CPoint {
        x: p[0] * w,
        y: p[1] * w,
        z: 0.0,
        w,
    })
    .into();
    let knots = [0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0];
    let inner = BSplineCurve::from_data(3, 6, 10, 3, &net, &knots).unwrap();
    let c = det::cos(PI / 4.0);
    let outline = vec![
        arc(0.0, 0.0, 20.0, 0.0, 90.0),
        flat([0.0, 20.0], [0.0, 5.0]),
        arc(0.0, 0.0, 5.0, 45.0, 90.0),
        flat([5.0 * c, 5.0 * c], p3),
        Curve::from(inner),
        flat([10.0, 0.0], [20.0, 0.0]),
    ];
    let s = holed(&mut k, outline, vec![]);
    let (why, l) = refused(&mut k, &s, &[[20.0 * c, 20.0 * c]], -10.0);
    assert_eq!(why, ExtendRefusal::PastFarSide);
    assert!(l.is_some_and(|l| l > 9.99 && l < 10.0 + 1e-9), "{l:?}");
}

/// The same on a curved face: the L of [`an_arc_at_an_inner_corner_of_a_cylinder_is_pulled_back`],
/// its bottom arc pulled up 7 onto the arc z = 7 that ends at the inner corner. The column above it is
/// left, a quarter turn of radius 10 and 8 high, 40 pi.
#[test]
fn an_arc_of_a_cylinder_pulled_onto_another_drops_it() {
    let mut k = Kernel::default();
    let surface = half_cylinder(&k);
    let part = |h: f64, from: f64, to: f64| {
        Curve::from(create_arc(Point3::new(0.0, 0.0, h), 10.0, from, to).unwrap())
    };
    let curves = vec![
        (arc_at(0.0, 10.0), OrientType::Same),
        (
            line([-10.0, 0.0, 0.0], [-10.0, 0.0, 15.0]),
            OrientType::Same,
        ),
        (part(15.0, 90.0, 180.0), OrientType::Opposite),
        (line([0.0, 10.0, 15.0], [0.0, 10.0, 7.0]), OrientType::Same),
        (part(7.0, 0.0, 90.0), OrientType::Opposite),
        (line([10.0, 0.0, 7.0], [10.0, 0.0, 0.0]), OrientType::Same),
    ];
    let (b, f) = face_on(&mut k, surface, curves);
    let e = edge_at(&k, &b, [0.0, 10.0, 0.0]);
    let mut out = shrink_trim(&mut k, &b, f, &[e], 7.0).unwrap();
    let a = area(&k, &mut out.brep, out.face);
    assert!((a - 40.0 * PI).abs() < 1e-5 * 40.0 * PI, "{a}");
    assert!(out.added.is_empty());
}

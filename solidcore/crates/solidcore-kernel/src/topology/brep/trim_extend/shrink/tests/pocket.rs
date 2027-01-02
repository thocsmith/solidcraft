//! An edge pulled back onto a side that runs back along it, one curve with a part of it off the
//! moved edge between two of the points it is read at ([`LOOKED_AT`]): what lies behind a part that
//! goes out past the moved edge would be lost with the side.

use super::*;
use crate::nurbs::b_spline_curve::BSplineCurve;

/// The cubic B-spline of these knots on z = 0 from (20, 10) to (10, 10) or, `side` -1, its mirror
/// image in x = 0: x = 20 - 10t (its points' x at the means of their three inner knots), and y = 10 but
/// for the points `up`, by so much.
fn back(knots: &[f64], up: &[(usize, f64)], side: f64) -> Curve {
    let count = knots.len() - 4;
    let points: Vec<CPoint> = (0..count)
        .map(|i| {
            let mean = (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0;
            let y = up.iter().find(|(j, _)| *j == i).map_or(0.0, |(_, h)| *h);
            CPoint {
                x: side * (20.0 - 10.0 * mean),
                y: 10.0 + y,
                z: 0.0,
                w: 1.0,
            }
        })
        .collect();
    Curve::from(BSplineCurve::from_data(3, count - 1, knots.len() - 1, 3, &points, knots).unwrap())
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
/// point, would be lost with the foot when y = 0 is pulled back 10: refused.
#[test]
fn a_pocket_before_the_first_point_off_the_line_is_not_lost() {
    let mut k = Kernel::default();
    let knots = [
        0.0, 0.0, 0.0, 0.0, 0.25, 0.296_875, 0.343_75, 0.390_625, 0.4375, 0.7, 1.0, 1.0, 1.0, 1.0,
    ];
    for side in [1.0, -1.0] {
        let top = back(&knots, &[(4, 3.0), (8, -3.0), (9, 2.0)], side);
        let s = l_under(&mut k, top, 12.0, side);
        let (why, _) = refused(&mut k, &s, &[[side * 5.0, 0.0]], -10.0);
        assert_eq!(why, ExtendRefusal::PastFarSide, "{side}");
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
/// by 0.062, nothing would be lost, but that is not told from one that would: not supported.
#[test]
fn a_curved_side_along_the_moved_edge_is_proved_along_it() {
    let mut k = Kernel::default();
    let c = 20.0 * det::cos(PI / 4.0);
    let at = [[c, c]];
    for inner in [arc(0.0, 0.0, 10.0, 0.0, 45.0), round_back(None)] {
        let s = round_l(&mut k, inner);
        let (a, added) = moved(&mut k, &s, &at, -10.0);
        assert!((a - 75.0 * PI / 8.0).abs() < 1e-5, "{a}");
        assert_eq!(added, 0);
    }
    let s = round_l(&mut k, round_back(Some(0.2)));
    let (why, l) = refused(&mut k, &s, &at, -10.0);
    assert_eq!(why, ExtendRefusal::PastFarSide);
    assert!(l.is_some_and(|l| l > 9.99 && l < 10.0 + 1e-9), "{l:?}");
    let s = round_l(&mut k, round_back(Some(1.5)));
    assert_eq!(unsupported_at(&mut k, &s, at[0], 10.0), NOT_ALONG);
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

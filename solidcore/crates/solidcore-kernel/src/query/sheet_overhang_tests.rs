//! Sheets by hand value, given as they are drawn, as a trim leaves them, and what it leaves of the
//! others.

use super::*;
use crate::geom::axis2_placement::Axis2Placement;
use crate::math::det::DetMath;
use crate::nurbs::b_spline_curve::BSplineCurve;
use crate::nurbs::b_spline_surface::BSplineSurface;
use crate::nurbs::math::CPoint;
use crate::primitive::api_curves::{create_arc, create_line_segment};
use crate::primitive::api_trim_ops::create_planar_faces;
use crate::surface::cone::p1::Cone;
use crate::surface::surface::Surface;
use crate::topology::brep::sheet::sheet_on;

type P3 = [f64; 3];
/// The other sheet, where the edge leaves it, and the length.
type Want = (usize, Option<P3>, f64);

const TOL: f64 = 1e-4;

fn planar(sides: &[Curve]) -> Brep {
    create_planar_faces(&mut Kernel::default(), sides).unwrap()
}

/// The flat sheet with these corners, in order.
fn flat(corners: &[P3]) -> Brep {
    let ends = corners.iter().zip(corners.iter().cycle().skip(1));
    planar(&ends.map(|(a, b)| line(*a, *b)).collect::<Vec<_>>())
}

fn line(a: P3, b: P3) -> Curve {
    create_line_segment(Point3::from(a), Point3::from(b))
        .unwrap()
        .into()
}

/// z = 0 over x `x` and y `y`.
fn floor(x: [f64; 2], y: [f64; 2]) -> Brep {
    flat(&[
        [x[0], y[0], 0.0],
        [x[1], y[0], 0.0],
        [x[1], y[1], 0.0],
        [x[0], y[1], 0.0],
    ])
}

/// x = 0 over y 0..100, from z = `low` to 30.
fn wall(low: f64) -> Brep {
    flat(&[
        [0.0, 0.0, low],
        [0.0, 100.0, low],
        [0.0, 100.0, 30.0],
        [0.0, 0.0, 30.0],
    ])
}

fn check(
    own: &Brep,
    mut drawn: Brep,
    mut others: Vec<Brep>,
    by: &[usize],
    told: &[P3],
    want: &[Want],
) {
    let told: Vec<Point3> = told.iter().map(|p| Point3::from(*p)).collect();
    let found = overhangs(
        &mut Kernel::default(),
        own,
        &mut drawn,
        &mut others,
        by,
        &told,
        TOL,
    )
    .unwrap();
    assert_eq!(found.len(), want.len(), "{found:?}");
    for (found, (on, at, long)) in found.iter().zip(want) {
        assert_eq!(found.on, *on, "{found:?}");
        assert!((found.long - long).abs() < 1e-6, "{found:?} against {long}");
        assert_eq!(found.at.is_some(), at.is_some(), "{found:?}");
        if let (Some(p), Some(at)) = (found.at, at) {
            assert!(
                p.distance(Point3::from(*at)) < 1e-6,
                "{found:?} against {at:?}"
            );
        }
    }
}

/// A wall 100 wide brought down 5 to a floor: as wide or wider, narrower at one end, at both, in two
/// parts with a gap between. The sides of the 5 added, and all of a wall drawn down to it, are nothing.
#[test]
fn a_wall_runs_off_one_end_both_ends_or_over_a_gap() {
    let x = [0.0, 40.0];
    let brought =
        |others: Vec<Brep>, want: &[Want]| check(&wall(0.0), wall(5.0), others, &[0], &[], want);
    brought(vec![floor(x, [0.0, 100.0])], &[]);
    brought(vec![floor(x, [-10.0, 120.0])], &[]);
    brought(
        vec![floor(x, [0.0, 70.0])],
        &[(0, Some([0.0, 70.0, 0.0]), 30.0)],
    );
    let both = [
        (0, Some([0.0, 10.0, 0.0]), 10.0),
        (0, Some([0.0, 80.0, 0.0]), 20.0),
    ];
    brought(vec![floor(x, [10.0, 80.0])], &both);
    let l = |p: [f64; 2]| [p[0], p[1], 0.0];
    let notched = [
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 100.0],
        [0.0, 100.0],
        [0.0, 63.0],
        [9.0, 63.0],
        [9.0, 41.0],
        [0.0, 41.0],
    ];
    brought(
        vec![flat(&notched.map(l))],
        &[(0, Some([0.0, 41.0, 0.0]), 22.0)],
    );
    // On nothing of the floor.
    brought(vec![floor([3.0, 40.0], [0.0, 100.0])], &[(0, None, 100.0)]);
    check(
        &wall(0.0),
        wall(0.0),
        vec![floor(x, [0.0, 70.0])],
        &[0],
        &[],
        &[],
    );
}

/// The same wall over a floor to y = 70: a third sheet closes the rest of its edge, or 20 of it; it is
/// named with the sheets that cut it alone, and not where a place on it is told already.
#[test]
fn a_third_sheet_closes_what_is_left_and_a_told_place_is_not_told_again() {
    let (near, x) = (floor([0.0, 40.0], [0.0, 70.0]), [-20.0, 0.0]);
    let brought = |others: Vec<Brep>, by: &[usize], told: &[P3], want: &[Want]| {
        check(&wall(0.0), wall(5.0), others, by, told, want);
    };
    brought(
        vec![
            near.clone_standing_for_self().unwrap(),
            floor(x, [70.0, 100.0]),
        ],
        &[0],
        &[],
        &[],
    );
    let rest = [(0, Some([0.0, 70.0, 0.0]), 10.0)];
    brought(
        vec![
            near.clone_standing_for_self().unwrap(),
            floor(x, [80.0, 100.0]),
        ],
        &[0],
        &[],
        &rest,
    );
    brought(vec![near.clone_standing_for_self().unwrap()], &[], &[], &[]);
    brought(
        vec![near.clone_standing_for_self().unwrap()],
        &[0],
        &[[0.0, 91.0, 0.0]],
        &[],
    );
    let still = [(0, Some([0.0, 70.0, 0.0]), 30.0)];
    brought(vec![near], &[0], &[[0.0, 50.0, 0.0]], &still);
}

/// A half disc on z = 0 whose arc of radius 10 about the origin was made from one of radius 9, over a
/// floor that ends at y = 10 sin 30°: the arc is off it from 30 to 150 degrees, 10 · 2π / 3 long.
#[test]
fn the_part_of_an_arc_past_a_side_has_the_arcs_length() {
    let half = |r: f64| {
        let arc = create_arc(Point3::new(0.0, 0.0, 0.0), r, 0.0, 180.0).unwrap();
        planar(&[arc.into(), line([-r, 0.0, 0.0], [r, 0.0, 0.0])])
    };
    let low = -10.0 * 0.75_f64.sqrt();
    let long = 10.0 * 2.0 * std::f64::consts::PI / 3.0;
    // The straight side lies on the floor all along.
    check(
        &half(10.0),
        half(9.0),
        vec![floor([-20.0, 20.0], [-5.0, 5.0])],
        &[0],
        &[],
        &[(0, Some([low, 5.0, 0.0]), long)],
    );
    check(
        &half(10.0),
        half(9.0),
        vec![floor([-20.0, 20.0], [-5.0, 15.0])],
        &[0],
        &[],
        &[],
    );
}

/// The sheet z = x² / 40 for x from -20 to 20 and y from `y[0]` to `y[1]`, as a B-spline surface.
fn dish(y: [f64; 2]) -> Brep {
    let row = |x: f64, z: f64| y.map(|y| CPoint::new(x, y, z, 1.0)).to_vec();
    let net = [row(-20.0, 10.0), row(0.0, -10.0), row(20.0, 10.0)];
    let (along, across) = ([0.0, 0.0, 0.0, 1.0, 1.0, 1.0], [0.0, 0.0, 1.0, 1.0]);
    let surface = BSplineSurface::from_data(2, 1, 2, 1, 5, 3, &net, &along, &across).unwrap();
    sheet_on(&mut Kernel::default(), Surface::from(surface), 1e-6)
        .unwrap()
        .0
}

/// The upright sheet x = 10 from z = `low` to 30 over y 0..100, its lower side in two edges that meet
/// at y = `part`.
fn upright(low: f64, part: f64) -> Brep {
    flat(&[
        [10.0, 0.0, low],
        [10.0, part, low],
        [10.0, 100.0, low],
        [10.0, 100.0, 30.0],
        [10.0, 0.0, 30.0],
    ])
}

/// Over the dish to y = 70, z = 2.5 at x = 10, an upright sheet runs 30 past it: in one edge, a
/// stretch of which is on the dish, and in two of which the outer goes on from the inner, wherever
/// they meet. So does one along x at y = 30 that follows the parabola on to x = 30, by its length
/// there, 20 (G(1.5) - G(1)) with G(u) = (u √(1 + u²) + asinh u) / 2.
#[test]
fn an_edge_that_goes_on_past_a_spline_sheet_is_named() {
    let want = [(0, Some([10.0, 70.0, 2.5]), 30.0)];
    for part in [70.0, 40.0, 85.0] {
        check(
            &upright(2.5, part),
            upright(6.0, part),
            vec![dish([0.0, 70.0])],
            &[0],
            &[],
            &want,
        );
        check(
            &upright(2.5, part),
            upright(6.0, part),
            vec![dish([0.0, 100.0])],
            &[0],
            &[],
            &[],
        );
    }
    let along = |low: f64| {
        let ends = [[-20.0, 30.0, 10.0 + low], [30.0, 30.0, 22.5 + low]];
        let net =
            [ends[0], [5.0, 30.0, low - 15.0], ends[1]].map(|[x, y, z]| CPoint::new(x, y, z, 1.0));
        let under =
            BSplineCurve::from_data(3, 2, 5, 2, &net, &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]).unwrap();
        let top = [[30.0, 30.0, 60.0], [-20.0, 30.0, 60.0]];
        planar(&[
            under.into(),
            line(ends[1], top[0]),
            line(top[0], top[1]),
            line(top[1], ends[0]),
        ])
    };
    let g = |u: f64| 0.5 * (u * (1.0 + u * u).sqrt() + u.det_asinh());
    let want = [(0, Some([20.0, 30.0, 10.0]), 20.0 * (g(1.5) - g(1.0)))];
    check(
        &along(0.0),
        along(4.0),
        vec![dish([0.0, 70.0])],
        &[0],
        &[],
        &want,
    );
}

/// A wall on x = 30 brought to a pipe about the y axis of radius 50 that ends at y = 70: its lower side,
/// on z = 40, is off the pipe for 30, also where it only starts past the pipe's end. The same a hundred
/// times smaller and larger.
#[test]
fn an_edge_on_the_cylinder_past_a_pipes_end_is_named() {
    let k = Kernel::default();
    for size in [0.01, 1.0, 100.0] {
        let pipe = |long: f64| {
            let (z, x) = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0));
            let at = Axis2Placement::new(Point3::new(0.0, 0.0, 0.0), z, x);
            let round = Cone::create_canonical_bounded_cylinder(
                &k,
                &at,
                50.0 * size,
                0.0,
                90.0,
                long * size,
            );
            sheet_on(
                &mut Kernel::default(),
                Surface::from(round.unwrap()),
                1e-6 * size,
            )
            .unwrap()
            .0
        };
        let wall = |z: f64, part: Option<f64>| {
            let foot = [Some(0.0), part, Some(100.0)]
                .into_iter()
                .flatten()
                .map(|y| [30.0, y, z]);
            let all: Vec<P3> = foot
                .chain([[30.0, 100.0, 90.0], [30.0, 0.0, 90.0]])
                .collect();
            flat(&all.iter().map(|p| p.map(|x| x * size)).collect::<Vec<_>>())
        };
        for part in [None, Some(70.0), Some(85.0)] {
            for (long, off) in [(70.0, 1), (100.0, 0)] {
                let (own, mut drawn) = (wall(40.0, part), wall(47.0, part));
                let found = overhangs(
                    &mut Kernel::default(),
                    &own,
                    &mut drawn,
                    &mut [pipe(long)],
                    &[0],
                    &[],
                    1e-4 * size,
                )
                .unwrap();
                assert_eq!(found.len(), off, "{size} {part:?}: {found:?}");
                for found in found {
                    let at = Point3::new(30.0, 70.0, 40.0) * size;
                    assert!(
                        found.at.unwrap().distance(at) < 1e-6 * size,
                        "{size} {part:?}: {found:?}"
                    );
                    assert!(
                        (found.long - 30.0 * size).abs() < 1e-6 * size,
                        "{size} {part:?}: {found:?}"
                    );
                }
            }
        }
    }
}

/// A plate on z = 5, x ±`half`, drawn from y = 40 to 15 and brought to a pipe about z of radius 10, open
/// toward -y: it ends on the pipe all along, in an arc. Its sides are 15 or √75 less of y longer and close
/// nothing, also where they are tangent to the arc, at `half` = 10; in one edge each, and in two of which
/// one is the side as drawn. Where the pipe is lower than the plate, the arc is all that is named.
#[test]
fn the_sides_of_a_plate_as_wide_as_the_pipe_it_is_brought_to_are_not_named() {
    let k = Kernel::default();
    let pipe = |high: f64| {
        let (x, y) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        let at = Axis2Placement::new(Point3::new(0.0, 0.0, 0.0), x, y);
        let round = Cone::create_canonical_bounded_cylinder(&k, &at, 10.0, 0.0, 180.0, high);
        sheet_on(&mut Kernel::default(), Surface::from(round.unwrap()), 1e-6)
            .unwrap()
            .0
    };
    let turn = std::f64::consts::PI;
    for (half, from, low) in [(10.0, 0.0, 0.0), (5.0, 60.0, 75.0_f64.sqrt())] {
        let at = |x: f64, y: f64| [x, y, 5.0];
        let drawn = || {
            flat(&[
                at(-half, 15.0),
                at(half, 15.0),
                at(half, 40.0),
                at(-half, 40.0),
            ])
        };
        for parts in [1, 2] {
            let arc = create_arc(Point3::new(0.0, 0.0, 5.0), 10.0, from, 180.0 - from).unwrap();
            let mut sides = vec![arc.into()];
            let mut round = vec![at(-half, low)];
            if parts == 2 {
                round.push(at(-half, 15.0));
            }
            round.extend([at(-half, 40.0), at(half, 40.0)]);
            if parts == 2 {
                round.push(at(half, 15.0));
            }
            round.push(at(half, low));
            sides.extend(round.windows(2).map(|w| line(w[0], w[1])));
            let own = planar(&sides);
            check(&own, drawn(), vec![pipe(20.0)], &[0], &[], &[]);
            let arc = 10.0 * turn * (180.0 - 2.0 * from) / 180.0;
            check(&own, drawn(), vec![pipe(3.0)], &[0], &[], &[(0, None, arc)]);
        }
    }
}

/// Where the edge leaves the other sheet at a small angle, past the end of what is on it by many times
/// the tolerance it is still near: 11.3 degrees at a floor's slanted side, on either half of the floor,
/// and 11.5 at the rim of a disc of radius 50 cut 49 from its middle. It leaves where the two cross.
#[test]
fn an_edge_that_leaves_at_a_small_angle_leaves_where_they_cross() {
    let l = |p: [f64; 2]| [p[0], p[1], 0.0];
    let left = [
        [-20.0, 0.0],
        [0.0, 0.0],
        [0.0, 70.0],
        [-10.0, 120.0],
        [-20.0, 120.0],
    ];
    let right = [[0.0, 0.0], [10.0, 0.0], [10.0, 20.0], [0.0, 70.0]];
    for half in [flat(&left.map(l)), flat(&right.map(l))] {
        let want = [(0, Some([0.0, 70.0, 0.0]), 30.0)];
        check(&wall(0.0), wall(3.0), vec![half], &[0], &[], &want);
    }
    let end = 99.0_f64.sqrt();
    let from = 0.98_f64.det_acos().to_degrees();
    let arc = create_arc(Point3::new(0.0, 0.0, 0.0), 50.0, from, 360.0 - from).unwrap();
    let disc = planar(&[arc.into(), line([49.0, -end, 0.0], [49.0, end, 0.0])]);
    let upright = |low: f64| {
        flat(&[
            [49.0, -30.0, low],
            [49.0, 30.0, low],
            [49.0, 30.0, 30.0],
            [49.0, -30.0, 30.0],
        ])
    };
    let want = [-end, end].map(|y| (0, Some([49.0, y, 0.0]), 30.0 - end));
    check(&upright(0.0), upright(3.0), vec![disc], &[0], &[], &want);
}

/// A wall over a floor with 50 notches, 1 wide and 1 apart: a sheet of some 200 edges. Each notch is
/// named.
#[test]
fn every_notch_of_a_long_row_is_named() {
    let mut row = vec![[40.0, 100.0, 0.0], [40.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
    let mut want = Vec::new();
    for i in 0..50 {
        let y = 2.0 * f64::from(i) + 0.5;
        row.extend([[0.0, y], [9.0, y], [9.0, y + 1.0], [0.0, y + 1.0]].map(|[x, y]| [x, y, 0.0]));
        want.push((0, Some([0.0, y, 0.0]), 1.0));
    }
    row.push([0.0, 100.0, 0.0]);
    check(&wall(0.0), wall(5.0), vec![flat(&row)], &[0], &[], &want);
}

/// An upright sheet drawn from z = 5 to 30 and brought down to a floor. A sheet on y = 100 cuts it too, but
/// is left only under z = 0: the side there is in its plane and was open as drawn, and is only 5
/// longer. Left from z = 5 up, that sheet holds the side as drawn, and the 5 under it are named.
#[test]
fn a_side_that_was_open_as_drawn_and_only_goes_on_is_not_named() {
    let end = |z: [f64; 2]| {
        flat(&[
            [-20.0, 100.0, z[0]],
            [20.0, 100.0, z[0]],
            [20.0, 100.0, z[1]],
            [-20.0, 100.0, z[1]],
        ])
    };
    let under = || floor([-20.0, 20.0], [0.0, 100.0]);
    for (z, want) in [
        ([-9.0, 0.0], vec![]),
        ([5.0, 40.0], vec![(1, Some([0.0, 100.0, 5.0]), 5.0)]),
    ] {
        let others = vec![under(), end(z)];
        check(&wall(0.0), wall(5.0), others, &[1, 0], &[], &want);
    }
}

/// A length that is no tolerance is refused.
#[test]
fn a_bad_tolerance_is_refused() {
    for tol in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let refused = overhangs(
            &mut Kernel::default(),
            &wall(0.0),
            &mut wall(5.0),
            &mut [],
            &[],
            &[],
            tol,
        );
        assert!(refused.is_err(), "{tol}");
    }
}

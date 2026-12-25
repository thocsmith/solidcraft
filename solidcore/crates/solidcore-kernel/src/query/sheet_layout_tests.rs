//! Sheets read off their bodies, laid out and met, by hand value: what [`lay_out`] and [`shared`]
//! give to [`stretches`], and the lengths that come of it.

use std::collections::BTreeSet;

use super::super::sheet_contacts::{settle, Contacts};
use super::super::sheet_stretches::{stretches, Taken};
use super::*;
use crate::curve::curve::Curve;
use crate::geom::axis2_placement::Axis2Placement;
use crate::math::det::DetMath;
use crate::nurbs::b_spline_surface::BSplineSurface;
use crate::nurbs::math::{CPoint, NOW};
use crate::nurbs::srf_basic::Surface as Net;
use crate::primitive::api_curves::create_line_segment;
use crate::primitive::api_trim_ops::create_planar_faces;
use crate::surface::cone::Cone;
use crate::surface::sphere::{Sphere, SphereOptions};
use crate::topology::brep::sheet::sheet_on;

const PI: f64 = std::f64::consts::PI;

type P3 = [f64; 3];

fn point([x, y, z]: P3) -> Point3 {
    Point3::new(x, y, z)
}

/// The flat sheet with these corners, in order, to keep the piece with `keep`.
fn flat(corners: &[P3], keep: P3) -> Drawn {
    let mut k = Kernel::default();
    let next = corners.iter().cycle().skip(1);
    let sides: Vec<Curve> = corners
        .iter()
        .zip(next)
        .map(|(a, b)| Curve::from(create_line_segment(point(*a), point(*b)).unwrap()))
        .collect();
    let b = create_planar_faces(&mut k, &sides).unwrap();
    Drawn::read(&k, &b, &[point(keep)], 1e-6).unwrap()
}

/// z = `z` over a box in x and y.
fn level(z: f64, [a, b]: [f64; 2], [c, d]: [f64; 2], keep: P3) -> Drawn {
    flat(&[[a, c, z], [b, c, z], [b, d, z], [a, d, z]], keep)
}

/// The sheet over y in 0..`long` that runs from `from` to `to` in x and z.
fn strip(from: [f64; 2], to: [f64; 2], long: f64, keep: P3) -> Drawn {
    let ([a, b], [c, d]) = (from, to);
    flat(
        &[[a, 0.0, b], [a, long, b], [c, long, d], [c, 0.0, d]],
        keep,
    )
}

/// The arch of radius `r` about the y axis over y in 0..`long`, from the angle `from` to `to`
/// (degrees, 0 at +x and 90 at +z).
fn arch(r: f64, [from, to]: [f64; 2], long: f64, keep: P3) -> Drawn {
    let mut k = Kernel::default();
    // X x Z = -Y: the axis runs toward -y from y = `long`.
    let at = Axis2Placement::new(Vec3::new(0.0, long, 0.0), Vec3::X, Vec3::Z);
    let c = Cone::create_canonical_bounded_cylinder(&k, &at, r, from, to, long).unwrap();
    let (b, _) = sheet_on(&mut k, Surface::from(c), 1e-6).unwrap();
    Drawn::read(&k, &b, &[point(keep)], 1e-6).unwrap()
}

/// The B-spline sheet of degree 1 both ways through four corners, the first two along one side and
/// the last two along the opposite one. `one`: it cuts as one surface, run straight on where it ends.
fn patch(corners: [P3; 4], keep: P3, one: bool) -> Drawn {
    let mut k = Kernel::default();
    let [a, b, c, d] = corners.map(|[x, y, z]| CPoint::new(x, y, z, NOW));
    let knots = || vec![0.0, 0.0, 1.0, 1.0];
    let n = Net::new(vec![vec![a, b], vec![c, d]], 1, 1, knots(), knots()).unwrap();
    let s = Surface::from(BSplineSurface::from_gw_nurb(&n));
    let (b, _) = sheet_on(&mut k, s, 1e-6).unwrap();
    let mut read = Drawn::read(&k, &b, &[point(keep)], 1e-6).unwrap();
    (read.laid.one, read.straight) = (one, one);
    read
}

/// The upright [`patch`] over the line from `from` to `to` in x and y, z -5..5, to keep its top.
fn upright(from: [f64; 2], to: [f64; 2], keep: [f64; 2], one: bool) -> Drawn {
    let ([a, b], [c, d], [x, y]) = (from, to, keep);
    let corners = [[a, b, -5.0], [a, b, 5.0], [c, d, -5.0], [c, d, 5.0]];
    patch(corners, [x, y, 3.0], one)
}

/// A list laid out and decided.
struct Met {
    sheets: Vec<Drawn>,
    curves: Vec<Shared>,
    taken: Taken,
    contacts: Contacts,
}

/// The list, each sheet carried on as far as it may go.
fn meet(sheets: Vec<Drawn>) -> Met {
    meet_as(sheets, true)
}

/// [`meet`], or with `carried` false the sheets as they are drawn.
fn meet_as(mut sheets: Vec<Drawn>, carried: bool) -> Met {
    let mut k = Kernel::default();
    lay_out(&k, &mut sheets, carried).unwrap();
    let curves = shared(&mut k, &sheets).unwrap();
    let laid: Vec<Laid> = sheets.iter().map(|d| d.laid.clone()).collect();
    let on = |sheet: usize, chart: usize, way| straight(&k, &sheets[sheet], chart, way);
    let taken = stretches(&laid, &curves, &on, &mut || Ok(())).unwrap();
    let contacts = settle(&taken.cells, &taken.stretches, &mut || Ok(())).unwrap();
    Met {
        sheets,
        curves,
        taken,
        contacts,
    }
}

impl Met {
    /// The points of a shared curve between the two sheets, as each of them has it.
    fn curve(&self, i: usize, j: usize) -> Vec<[Point3; 2]> {
        let k = Kernel::default();
        let found: Vec<&Shared> = self.curves.iter().filter(|s| s.sheets == [i, j]).collect();
        assert_eq!(found.len(), 1, "curves of {i} and {j}");
        let s = found[0];
        let on = |which: usize, p: Place| {
            let own = &self.sheets[s.sheets[which]].owns[s.charts[which]];
            own.surface.evaluate_point(&k, own.params(p)).unwrap()
        };
        s.line.iter().map(|p| [on(0, p[0]), on(1, p[1])]).collect()
    }

    /// The pairs cut, both ways, and each length by the sheet and the middle of its side.
    fn check(&self, cuts: &[(usize, usize)], lengths: &[(usize, P3, f64)]) {
        let both: BTreeSet<(usize, usize)> = cuts
            .iter()
            .flat_map(|(a, b)| [(*a, *b), (*b, *a)])
            .collect();
        assert_eq!(self.contacts.cuts, both);
        let got = self.taken.lengths(&self.contacts);
        for ((i, edge), by) in &got {
            let at = self.sheets[*i].edges[*edge].1;
            let want = lengths
                .iter()
                .find(|(s, p, _)| s == i && point(*p).distance(at) < 1e-6);
            let want = want.unwrap_or_else(|| panic!("sheet {i} continued at {at:?} by {by}"));
            // A round curve is found to 3e-6 of the sheets' size.
            assert!(
                (by - want.2).abs() < 1e-5 * (1.0 + want.2),
                "sheet {i} at {at:?}: {by}, not {}",
                want.2
            );
        }
        assert_eq!(got.len(), lengths.len(), "{got:?}");
    }
}

/// A plane has no curve past the box it was made over. The kernel makes one round a face of radius
/// R as a square of half side 1.1 R, so over boxes 1000 wider all round:
/// - a wall 30 long and 20 high (R = 5 sqrt 13), 12 over a floor, has its middle 22 over it and its
///   plane ends 19.83 below that: the two share nothing;
/// - 5 over it they do, but a line of at most twice both radii of the planes' own boxes each way,
///   2 * 2 * 1.1 (R + R'), R' = 25 the floor's, times sqrt 2 more where a plane is turned in its
///   box: 267.8;
/// - made anew over the boxes asked for they share the line right across, y -1000 to 1030, and not
///   much past that.
#[test]
fn a_plane_is_made_anew_over_the_box_asked_for() {
    let k = Kernel::default();
    let floor = level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]);
    for (gap, drawn) in [(5.0, 1), (12.0, 0)] {
        let keep = [20.0, 15.0, gap + 10.0];
        let wall = strip([20.0, gap], [20.0, gap + 20.0], 30.0, keep);
        let (a, b) = (&floor.owns[0], &wall.owns[0]);
        let (on_a, on_b) = (a.wider(1000.0), b.wider(1000.0));
        let long = |x: &Surface, y: &Surface| -> Vec<f64> {
            let found = sections(&k, [x, y], [&on_a, &on_b], 1e-4, 1e-3).unwrap();
            let ends = found
                .iter()
                .map(|s| (s.points[0], *s.points.last().unwrap()));
            ends.map(|(p, q)| p.distance(q)).collect()
        };
        let as_drawn = long(&a.surface, &b.surface);
        assert_eq!(as_drawn.len(), drawn, "{gap}");
        let most = 4.0 * 1.1 * (25.0 + 5.0 * 13.0_f64.sqrt()) * 2.0_f64.sqrt();
        assert!(as_drawn.iter().all(|l| *l < most + 1e-3), "{as_drawn:?}");
        let anew = long(&widened(&a.surface, &on_a), &widened(&b.surface, &on_b));
        assert_eq!(anew.len(), 1);
        assert!((2030.0 - 1e-3..2100.0).contains(&anew[0]), "{anew:?}");
    }
}

/// Lengths along a cylinder are those of its arc, R times the angle, at any place and not only at
/// the ends of the parts it is measured in; and back again to the same place.
#[test]
fn a_length_round_a_cylinder_is_that_of_the_arc() {
    let k = Kernel::default();
    let mut sheets = [
        arch(10.0, [3.0, 90.0], 120.0, on_arch(45.0, 60.0)),
        level(0.0, [-20.0, 30.0], [-5.0, 125.0], [0.0, 60.0, 0.0]),
    ];
    lay_out(&k, &mut sheets, true).unwrap();
    let own = &sheets[0].owns[0];
    let at = |angle: f64| {
        let p = point(on_arch(angle, 60.0));
        let (uv, _) = foot(&k, &own.surface, &own.over, p).unwrap().unwrap();
        (uv, own.place(own.nearest_copy(uv)))
    };
    let from = at(46.5).1;
    for i in -57..=57 {
        let turn = 1.7 * f64::from(i);
        let (uv, to) = at(46.5 + turn);
        let long = (to[0] - from[0]).abs();
        assert!(
            (long - 10.0 * turn.abs().to_radians()).abs() < 1e-6,
            "{turn}: {long}"
        );
        assert!((to[1] - from[1]).abs() < 1e-9);
        assert!(
            own.params(to).distance(own.nearest_copy(uv)) < 1e-12,
            "{turn}"
        );
    }
}

/// A wall over the middle of a floor, 5 short of it. They share x = 20, z = 0, as far as either
/// may go (50 sizes; the wall's is sqrt(30^2 + 20^2) = 36.06), and the wall's low side goes 5.
#[test]
fn a_wall_that_stops_short_of_a_floor() {
    let list = meet(vec![
        level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]),
        strip([20.0, 5.0], [20.0, 25.0], 30.0, [20.0, 15.0, 20.0]),
    ]);
    let curve = list.curve(0, 1);
    for [p, q] in &curve {
        assert!(p.distance(*q) < 1e-6, "{p:?} {q:?}");
        assert!((p.x - 20.0).abs() < 1e-6 && p.z.abs() < 1e-6, "{p:?}");
    }
    let ys = || curve.iter().map(|[p, _]| p.y);
    assert!(ys().fold(0.0, f64::min) < -50.0 * 36.05);
    assert!(ys().fold(0.0, f64::max) > 50.0 * 36.05);
    list.check(&[(0, 1)], &[(1, [20.0, 15.0, 5.0], 5.0)]);
    assert!(list.taken.endless(&list.contacts).is_empty());
}

/// The wall leans at 60 degrees through the line x = 20, z = 0, from 5 to 25 along itself: 5 again.
/// One upright with its low side from z = 5 at y = 0 to z = 8 at y = 30 goes 5 and 8 straight down
/// at its ends, and square to that side, as a side is continued, at most
/// 8 * 30 / sqrt(30^2 + 3^2) = 7.960298.
#[test]
fn a_leaning_wall_and_one_with_a_slanting_side() {
    let (c, s) = (0.5, 0.75_f64.sqrt());
    let floor = || level(0.0, [0.0, 40.0], [0.0, 30.0], [5.0, 15.0, 0.0]);
    let along = |t: f64| [20.0 + t * c, t * s];
    let [x, z] = along(15.0);
    let list = meet(vec![
        floor(),
        strip(along(5.0), along(25.0), 30.0, [x, 15.0, z]),
    ]);
    let [x, z] = along(5.0);
    list.check(&[(0, 1)], &[(1, [x, 15.0, z], 5.0)]);

    let corners = [
        [20.0, 0.0, 5.0],
        [20.0, 30.0, 8.0],
        [20.0, 30.0, 25.0],
        [20.0, 0.0, 25.0],
    ];
    let list = meet(vec![floor(), flat(&corners, [20.0, 15.0, 20.0])]);
    list.check(
        &[(0, 1)],
        &[(1, [20.0, 15.0, 6.5], 240.0 / 909.0_f64.sqrt())],
    );
}

/// A wall over a long floor, a triangle on its point: from (20, 2) up at 3 in 4 both ways to z = 14.
/// Both its low sides are continued, and its top runs level with the floor, so nothing closes what it
/// gains: each side goes no farther than the wall runs back from it, 16 (0.6) + 12 (0.8) = 19.2, and
/// not to the floor's ends, 0.6 (80) + 1.6 = 49.6. They come together 2 (0.8) = 1.6 on, at x = 20.
#[test]
fn a_piece_nothing_closes_goes_no_farther_than_it_is_long() {
    let list = meet(vec![
        level(0.0, [-60.0, 100.0], [0.0, 30.0], [0.0, 5.0, 0.0]),
        flat(
            &[[20.0, 15.0, 2.0], [36.0, 15.0, 14.0], [4.0, 15.0, 14.0]],
            [20.0, 15.0, 12.0],
        ),
    ]);
    list.check(
        &[(0, 1)],
        &[(1, [28.0, 15.0, 8.0], 19.2), (1, [12.0, 15.0, 8.0], 19.2)],
    );
    let endless = list.taken.endless(&list.contacts);
    let sheets: Vec<usize> = endless.iter().map(|(sheet, _)| *sheet).collect();
    assert_eq!(sheets, [1, 1], "both low sides: {endless:?}");
    for (sheet, of) in list.taken.needed(&list.contacts) {
        assert_eq!(sheet, 1);
        let p = point_at(&Kernel::default(), &list.sheets, &list.curves, of).unwrap();
        assert!(p.distance(Point3::new(20.0, 15.0, 0.0)) < 1e-6, "{p:?}");
    }
    // The floor is cut to both its ends, farther than the wall goes: it is the longer one there.
    let left = list.taken.left(&list.contacts, &list.curves);
    assert_eq!(left, []);
}

/// An arch of radius 10 from 30 to 90 degrees comes down to the floor z = 0 at x = 10, round
/// 30 degrees more: 10 pi / 6 along itself. Its other end would come round to x = -10 only after
/// 90 degrees, longer than the arch is: it stays.
#[test]
fn an_arch_that_stops_short_of_a_floor() {
    let list = meet(vec![
        level(0.0, [0.0, 40.0], [0.0, 20.0], [30.0, 10.0, 0.0]),
        arch(10.0, [30.0, 90.0], 20.0, on_arch(60.0, 10.0)),
    ]);
    // x = 10 and, on the plane beyond the floor, x = -10.
    let xs: Vec<f64> = list
        .curves
        .iter()
        .map(|s| {
            let own = &list.sheets[0].owns[0];
            let p = own
                .surface
                .evaluate_point(&Kernel::default(), own.params(s.line[0][0]))
                .unwrap();
            assert!(p.z.abs() < 1e-6, "{p:?}");
            p.x
        })
        .collect();
    assert!(xs.iter().any(|x| (x - 10.0).abs() < 1e-6), "{xs:?}");
    list.check(&[(0, 1)], &[(1, on_arch(30.0, 10.0), 10.0 * PI / 6.0)]);
}

/// The place on the arch of radius 10 at an angle (degrees) and a y.
fn on_arch(angle: f64, y: f64) -> P3 {
    let a = angle.to_radians();
    [10.0 * a.det_cos(), y, 10.0 * a.det_sin()]
}

/// An arch from 20 to 160 degrees over the floor z = -9: both feet come down to it, round to
/// -asin(0.9), measured along the arch, 10 (20 degrees + asin(0.9)) = 14.688286.
#[test]
fn an_arch_comes_round_to_a_floor_at_both_feet() {
    let list = meet(vec![
        level(-9.0, [-20.0, 20.0], [0.0, 30.0], [0.0, 15.0, -9.0]),
        arch(10.0, [20.0, 160.0], 30.0, [0.0, 15.0, 10.0]),
    ]);
    let round = 10.0 * (20.0_f64.to_radians() + 0.9_f64.det_asin());
    let feet = [20.0, 160.0].map(|a| (1, on_arch(a, 15.0), round));
    list.check(&[(0, 1)], &feet);
}

/// A wall over a trough, the arch of radius 10 below y from 210 to 330 degrees: it comes down 1 to
/// z = -5 at the trough's edges, and 6 to its lowest line, half way between them.
#[test]
fn a_wall_goes_to_the_lowest_place_of_a_trough() {
    let x = 10.0 * 0.75_f64.sqrt();
    let list = meet(vec![
        arch(10.0, [210.0, 330.0], 20.0, on_arch(270.0, 5.0)),
        flat(
            &[
                [-x, 10.0, -4.0],
                [x, 10.0, -4.0],
                [x, 10.0, 12.0],
                [-x, 10.0, 12.0],
            ],
            [0.0, 10.0, 6.0],
        ),
    ]);
    list.check(&[(0, 1)], &[(1, [0.0, 10.0, -4.0], 6.0)]);
}

/// A quarter arch, 3 degrees short of the floor, and a wall across its axis, farther off than the
/// arch is wide: each side goes its own way. Round the wall's plane the arch's surface is a whole
/// circle, so the wall is cut by it.
#[test]
fn a_quarter_arch_goes_a_length_of_its_own_at_each_side() {
    for gap in [3.0, 30.0, 50.0] {
        let y = 120.0 + gap;
        let wall = [
            [-20.0, y, -5.0],
            [30.0, y, -5.0],
            [30.0, y, 30.0],
            [-20.0, y, 30.0],
        ];
        let list = meet(vec![
            level(0.0, [-20.0, 30.0], [-5.0, y + 5.0], [0.0, 60.0, 0.0]),
            arch(10.0, [3.0, 90.0], 120.0, on_arch(45.0, 60.0)),
            flat(&wall, [2.0, y, 3.0]),
        ]);
        let down = (1, on_arch(3.0, 60.0), 10.0 * 3.0_f64.to_radians());
        let on = (1, on_arch(46.5, 120.0), gap);
        list.check(&[(0, 1), (0, 2), (1, 2)], &[down, on]);
    }
}

/// A pipe of radius 10 from z = 3 to 20, all round, comes down 3 to a floor; a cone from radius 8 at
/// z = 2 to 4 at z = 6 (45 degrees, its point at z = 10) 2 sqrt 2 along itself.
#[test]
fn a_sheet_closed_all_round_comes_down_to_a_floor() {
    let list = |[low, high]: [f64; 2], z: f64, long: f64| {
        let mut k = Kernel::default();
        let at = Axis2Placement::new(Vec3::new(0.0, 0.0, z), Vec3::X, Vec3::Y);
        let c = Cone::create_canonical(&k, &at, low, high, long, false, false).unwrap();
        let (b, _) = sheet_on(&mut k, Surface::from(c), 1e-6).unwrap();
        let keep = Point3::new(0.0, 0.5 * (low + high), z + 0.5 * long);
        meet(vec![
            level(0.0, [-30.0, 30.0], [-20.0, 20.0], [25.0, 0.0, 0.0]),
            Drawn::read(&k, &b, &[keep], 1e-6).unwrap(),
        ])
    };
    let pipe = list([10.0, 10.0], 3.0, 17.0);
    pipe.check(&[(0, 1)], &[(1, [-10.0, 0.0, 3.0], 3.0)]);
    let cone = list([8.0, 4.0], 2.0, 4.0);
    cone.check(&[(0, 1)], &[(1, [-8.0, 0.0, 2.0], 8.0_f64.sqrt())]);
}

/// Three walls 120 degrees apart that stop 2, 3 and 4 short of the line x = 0, z = 0 they would
/// share: each goes there, and is cut by both others.
#[test]
fn three_walls_that_stop_short_of_one_line() {
    let wall = |turn: f64, from: f64| {
        let (c, s) = (turn.to_radians().det_cos(), turn.to_radians().det_sin());
        let at = |t: f64| [t * c, t * s];
        let [x, z] = at(12.0);
        strip(at(from), at(20.0), 10.0, [x, 5.0, z])
    };
    let gaps = [2.0, 3.0, 4.0];
    let turns = [0.0, 120.0, 240.0];
    let list = meet(turns.iter().zip(gaps).map(|(t, g)| wall(*t, g)).collect());
    let side = |i: usize| {
        let t: f64 = f64::to_radians(turns[i]);
        (
            i,
            [gaps[i] * t.det_cos(), 5.0, gaps[i] * t.det_sin()],
            gaps[i],
        )
    };
    list.check(&[(0, 1), (0, 2), (1, 2)], &[side(0), side(1), side(2)]);
}

/// A pipe of radius 10 from z = 3 up and a funnel of radius 10 + z from z = 2 to 10 (45 degrees)
/// would come to a floor z = 0 in one circle: the pipe 3 and the funnel 2 sqrt 2 on, and each of the
/// three is cut by both others there.
#[test]
fn three_sheets_that_stop_short_of_one_circle() {
    let round = |[low, high]: [f64; 2], z: f64, long: f64| {
        let mut k = Kernel::default();
        let at = Axis2Placement::new(Vec3::new(0.0, 0.0, z), Vec3::X, Vec3::Y);
        let c = Cone::create_canonical(&k, &at, low, high, long, false, false).unwrap();
        let (b, _) = sheet_on(&mut k, Surface::from(c), 1e-6).unwrap();
        let keep = Point3::new(0.0, 0.5 * (low + high), z + 0.5 * long);
        Drawn::read(&k, &b, &[keep], 1e-6).unwrap()
    };
    let list = meet(vec![
        level(0.0, [-30.0, 30.0], [-20.0, 20.0], [25.0, 0.0, 0.0]),
        round([10.0, 10.0], 3.0, 17.0),
        round([12.0, 20.0], 2.0, 8.0),
    ]);
    list.check(
        &[(0, 1), (0, 2), (1, 2)],
        &[
            (1, [-10.0, 0.0, 3.0], 3.0),
            (2, [-12.0, 0.0, 2.0], 8.0_f64.sqrt()),
        ],
    );
}

/// An arch of radius 80 and two walls over it, y = 5 and x = -15, each 3 short of the other and above
/// it. The corner closes where the three meet: each wall has the arch's curve in a layout of its own,
/// and what lies between the two readings of it is no opening.
#[test]
fn a_corner_on_an_arch_leaves_nothing_open() {
    let list = meet(vec![
        arch(80.0, [70.0, 110.0], 40.0, [0.0, 20.0, 80.0]),
        flat(
            &[
                [-12.0, 5.0, 84.0],
                [25.0, 5.0, 84.0],
                [25.0, 5.0, 95.0],
                [-12.0, 5.0, 95.0],
            ],
            [10.0, 5.0, 90.0],
        ),
        flat(
            &[
                [-15.0, 8.0, 84.0],
                [-15.0, 38.0, 84.0],
                [-15.0, 38.0, 95.0],
                [-15.0, 8.0, 95.0],
            ],
            [-15.0, 25.0, 90.0],
        ),
    ]);
    let both = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];
    assert_eq!(list.contacts.cuts, BTreeSet::from(both));
    let left = list.taken.left(&list.contacts, &list.curves);
    assert!(left.is_empty(), "{left:?}");
}

/// A corner of three square sheets, each short of the others by its own length, with one more
/// that would have to go 1000 sideways to come to the walls, and of size 10 sqrt 2 goes at most
/// 50 sizes, 707.1: the corner is decided as it is without it, and it meets nothing. Every
/// side goes to the plane it heads to: the floor 3 to x = 0 and 2 to y = 0, the walls 5 and 4 down
/// and 2 and 3 along.
#[test]
fn a_corner_and_a_sheet_that_meets_nothing() {
    let corner = || {
        vec![
            level(0.0, [3.0, 40.0], [2.0, 30.0], [20.0, 15.0, 0.0]),
            flat(
                &[
                    [0.0, 2.0, 5.0],
                    [0.0, 30.0, 5.0],
                    [0.0, 30.0, 20.0],
                    [0.0, 2.0, 20.0],
                ],
                [0.0, 15.0, 10.0],
            ),
            flat(
                &[
                    [3.0, 0.0, 4.0],
                    [40.0, 0.0, 4.0],
                    [40.0, 0.0, 20.0],
                    [3.0, 0.0, 20.0],
                ],
                [20.0, 0.0, 10.0],
            ),
        ]
    };
    let want = [
        (0, [3.0, 16.0, 0.0], 3.0),
        (0, [21.5, 2.0, 0.0], 2.0),
        (1, [0.0, 16.0, 5.0], 5.0),
        (1, [0.0, 2.0, 12.5], 2.0),
        (2, [21.5, 0.0, 4.0], 4.0),
        (2, [3.0, 0.0, 12.0], 3.0),
    ];
    let pairs = [(0, 1), (0, 2), (1, 2)];
    meet(corner()).check(&pairs, &want);
    let mut more = corner();
    more.push(level(
        300.0,
        [1000.0, 1010.0],
        [1000.0, 1010.0],
        [1005.0, 1005.0, 300.0],
    ));
    meet(more).check(&pairs, &want);
}

/// A cylinder of radius 10 over 200 degrees: past each side its surface goes on over less than half
/// of the 160 degrees left open, and the two together stay short of all of it. A flat sheet goes on
/// without end; and a cylinder is there all round for the curves also where nothing is continued.
#[test]
fn the_sides_of_a_cylinder_do_not_come_round_to_each_other() {
    let mut k = Kernel::default();
    let at = |a: f64| {
        [
            10.0 * a.to_radians().det_cos(),
            15.0,
            10.0 * a.to_radians().det_sin(),
        ]
    };
    let list = || {
        vec![
            arch(10.0, [0.0, 200.0], 30.0, at(100.0)),
            level(-5.0, [-40.0, 40.0], [0.0, 30.0], [30.0, 15.0, -5.0]),
        ]
    };
    let mut sheets = list();
    lay_out(&k, &mut sheets, true).unwrap();
    let sides = &sheets[0].laid.charts[0].outline;
    let open = 10.0 * 160.0_f64.to_radians();
    let round: Vec<f64> = sides
        .iter()
        .map(|s| s.limit)
        .filter(|l| *l < open)
        .collect();
    assert_eq!(round.len(), 2, "{round:?}");
    let both: f64 = round.iter().sum();
    assert!(
        both < open * (1.0 - 1e-4) && both > open * (1.0 - 1e-2),
        "{both} of {open}"
    );
    let mut sheets = list();
    lay_out(&k, &mut sheets, false).unwrap();
    // z = -5 crosses the whole cylinder twice, x = -5 sqrt 3 on the arch as drawn or not.
    assert_eq!(shared(&mut k, &sheets).unwrap().len(), 2);
}

/// A cone from radius 20 on z = 0 to 8 on z = 40: a length past a straight edge is taken at the
/// middle of that edge, as it is where the edge runs from end to end, radius 14, and the cone is
/// unrolled. Of an edge cut short at a quarter the middle is at z = 5, where the radius is 18.5.
#[test]
fn a_length_past_a_side_is_measured_at_the_middle_of_its_edge() {
    let mut k = Kernel::default();
    let frame = Axis2Placement::new(Point3::default(), Vec3::X, Vec3::Y);
    let c = Cone::create_canonical(&k, &frame, 20.0, 8.0, 40.0, false, false).unwrap();
    let (b, _) = sheet_on(&mut k, Surface::from(c), 1e-6).unwrap();
    let mut sheets = vec![Drawn::read(&k, &b, &[point([0.0, 14.0, 20.0])], 1e-6).unwrap()];
    lay_out(&k, &mut sheets, true).unwrap();
    let drawn = &mut sheets[0];
    let straight = |r: &&mut Run| {
        let z = |p: Option<&Point3>| p.map_or(0.0, |p| p.z);
        (z(r.line.first()) - z(r.line.last())).abs() > 1.0
    };
    let edge = {
        let mut runs = drawn.owns[0].loops.iter_mut().flatten();
        runs.find(straight).unwrap().edge
    };
    let (round, by) = drawn.at_the_edge(&k, edge, 7.0).unwrap();
    assert!(round && (by - 7.0).abs() < 1e-9, "{by}");
    for run in drawn.owns[0].loops.iter_mut().flatten().filter(straight) {
        let up = run.line[0].z < 20.0;
        let last = run.on.len() - 1;
        let (low, high) = if up {
            (run.on[0], run.on[last])
        } else {
            (run.on[last], run.on[0])
        };
        let quarter = Point2::new(
            low.x + 0.25 * (high.x - low.x),
            low.y + 0.25 * (high.y - low.y),
        );
        run.on = if up {
            vec![low, quarter]
        } else {
            vec![quarter, low]
        };
        run.at = vec![0.0, 1.0];
    }
    let (round, by) = drawn.at_the_edge(&k, edge, 7.0).unwrap();
    assert!(round && (by - 7.0 * 18.5 / 14.0).abs() < 1e-9, "{by}");
}

/// A cone of radius 20 at z = 0 closes to a point at z = 40: at z = 10 it is 15 wide, more than the
/// upright sheet x = 1 is off its axis. The three cut each other as they do where the cone ends just
/// short of its point. The sheet x = 0 goes through the point itself.
#[test]
fn a_sheet_that_closes_to_a_point_is_cut_and_cuts_as_one_that_does_not() {
    let list = |top: f64, x: f64| {
        let mut k = Kernel::default();
        let at = Axis2Placement::new(Vec3::ZERO, Vec3::X, Vec3::Y);
        let c = Cone::create_canonical(&k, &at, 20.0, top, 40.0, false, false).unwrap();
        let (b, _) = sheet_on(&mut k, Surface::from(c), 1e-6).unwrap();
        let upright = [
            [x, -40.0, -20.0],
            [x, 40.0, -20.0],
            [x, 40.0, 80.0],
            [x, -40.0, 80.0],
        ];
        meet(vec![
            Drawn::read(&k, &b, &[Point3::new(-10.0, 0.0, 20.0)], 1e-6).unwrap(),
            flat(&upright, [x, 30.0, 50.0]),
            level(10.0, [-40.0, 40.0], [-40.0, 40.0], [30.0, 30.0, 10.0]),
        ])
    };
    for (top, x) in [(0.01, 1.0), (0.0, 1.0), (0.0, 0.0)] {
        list(top, x).check(&[(0, 1), (0, 2), (1, 2)], &[]);
    }
}

/// The upper half of a ball of radius 20, its rim at z = 0, and the upright sheet x = 1 over
/// z -20..80: as drawn, their arc ends within the upright sheet. Where the dome cuts as one surface it
/// cuts by the whole ball, along a closed circle, and the two cut each other. Where it cuts only as far
/// as it goes, one can go round the arc's ends, so that only the dome is cut; a floor at z = 10 takes
/// those ends away, and the upright sheet is cut along what is left of the arc. Whichever comes first.
#[test]
fn a_curve_that_ends_on_what_another_sheet_takes_away_cuts() {
    let dome = |one: bool| {
        let mut k = Kernel::default();
        let over = Extent2d::from_bounds(0.0, 0.0, 360.0, 90.0);
        let opts = SphereOptions::default();
        let s = Sphere::new(&k, Point3::ZERO, Vec3::X, Vec3::Y, over, 20.0, opts).unwrap();
        let (b, _) = sheet_on(&mut k, Surface::from(s), 1e-6).unwrap();
        let mut read = Drawn::read(&k, &b, &[Point3::new(-12.0, 0.0, 16.0)], 1e-6).unwrap();
        read.laid.one = one;
        read
    };
    let upright = || {
        let corners = [
            [1.0, -40.0, -20.0],
            [1.0, 40.0, -20.0],
            [1.0, 40.0, 80.0],
            [1.0, -40.0, 80.0],
        ];
        flat(&corners, [1.0, 30.0, 50.0])
    };
    let floor = || level(10.0, [-40.0, 40.0], [-40.0, 40.0], [30.0, 30.0, 10.0]);
    let two = meet_as(vec![dome(false), upright()], false);
    assert_eq!(two.contacts.cuts, BTreeSet::from([(0, 1)]));
    meet_as(vec![dome(true), upright()], false).check(&[(0, 1)], &[]);
    meet_as(vec![upright(), dome(true)], false).check(&[(0, 1)], &[]);
    for one in [false, true] {
        for list in [
            vec![dome(one), upright(), floor()],
            vec![upright(), floor(), dome(one)],
        ] {
            meet_as(list, false).check(&[(0, 1), (0, 2), (1, 2)], &[]);
        }
    }
}

/// A part of a ball or of a ring cuts a flat sheet by all of it, where all the sheet is on it:
/// - a ball of radius 20 and x = 12: a circle of radius 16, of which the part 60 degrees round and 45
///   up and down has two arcs (at its lowest and highest the circle is 53.13 degrees up);
/// - a ring 30 wide of a tube of 10, and z = 5: circles of radius 30 +- sqrt(75), together 120 pi
///   long, of which the part 60 degrees round and 45 up and down has an arc of the outer one.
#[test]
fn a_part_of_a_ball_or_a_ring_cuts_by_the_whole_of_it() {
    let over = Extent2d::from_bounds(-60.0, -45.0, 60.0, 45.0);
    let of = |s: Surface, keep: P3| {
        let mut k = Kernel::default();
        let (b, _) = sheet_on(&mut k, s, 1e-6).unwrap();
        let mut read = Drawn::read(&k, &b, &[point(keep)], 1e-6).unwrap();
        read.laid.one = true;
        read
    };
    let k = Kernel::default();
    let opts = SphereOptions::default();
    let ball = Sphere::new(&k, Point3::ZERO, Vec3::X, Vec3::Y, over, 20.0, opts).unwrap();
    let ball = || of(Surface::from(ball.clone()), [20.0, 0.0, 0.0]);
    let at = Axis2Placement::new(Vec3::ZERO, Vec3::X, Vec3::Y);
    let opts = TorusOptions::default();
    let ring = Torus::create_canonical(&k, &at, 30.0, 10.0, opts, Some(&over)).unwrap();
    let ring = || of(Surface::from(ring.clone()), [40.0, 0.0, 0.0]);
    let beside = || {
        let corners = [
            [12.0, -40.0, -40.0],
            [12.0, 40.0, -40.0],
            [12.0, 40.0, 40.0],
            [12.0, -40.0, 40.0],
        ];
        flat(&corners, [12.0, 30.0, 30.0])
    };
    let across = || level(5.0, [-50.0, 50.0], [-50.0, 50.0], [45.0, 45.0, 5.0]);
    for (list, long) in [
        (vec![ball(), beside()], 32.0 * PI),
        (vec![ring(), across()], 120.0 * PI),
    ] {
        let met = meet_as(list, false);
        met.check(&[(0, 1)], &[]);
        let ends = |s: &Shared| -> f64 {
            let on = s.line.iter().map(|p| p[1]);
            on.clone()
                .zip(on.skip(1))
                .map(|(a, b)| crate::math::det::hypot(a[0] - b[0], a[1] - b[1]))
                .sum()
        };
        let got: f64 = met.curves.iter().map(ends).sum();
        assert!((got - long).abs() < 1e-2 * long, "{got}, not {long}");
    }
}

/// A floor 40 by 30, and an upright sheet that ends within it at x = 20, on y = 12: on one surface it
/// cuts straight on to the floor's edge, x = 0, and as one of several it only is cut.
#[test]
fn a_sheet_on_one_surface_cuts_straight_on_past_its_end() {
    let floor = || level(0.0, [0.0, 40.0], [0.0, 30.0], [35.0, 3.0, 0.0]);
    let wall = |one: bool| upright([20.0, 12.0], [45.0, 12.0], [40.0, 12.0], one);
    let several = meet_as(vec![floor(), wall(false)], false);
    assert_eq!(several.contacts.cuts, BTreeSet::from([(1, 0)]));
    let one = meet_as(vec![floor(), wall(true)], false);
    one.check(&[(0, 1)], &[]);
    // Its curve, in one piece or two, ends off the floor on that side, and there it runs on.
    let k = Kernel::default();
    let mut ends: Vec<(f64, bool)> = Vec::new();
    for s in &one.curves {
        let own = &one.sheets[0].owns[s.charts[0]];
        for (p, on) in [s.line.first(), s.line.last()].into_iter().zip(s.past) {
            let uv = own.params(p.unwrap()[0]);
            ends.push((own.surface.evaluate_point(&k, uv).unwrap().x, on));
        }
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, last) = (ends[0], ends[ends.len() - 1]);
    assert!(first.0 < 1e-6 && first.1, "{ends:?}");
    assert!((last.0 - 45.0).abs() < 1e-6 && !last.1, "{ends:?}");
    meet_as(vec![wall(true), floor()], false).check(&[(0, 1)], &[]);
}

/// That floor and two such sheets, y = 12 from x = 20 and x = 22 up to y = 14: they cross at (22, 12)
/// and end just past there, within the floor. They close its corner between them, on one surface each
/// or not, and in any order.
#[test]
fn two_sheets_that_end_past_each_other_close_a_corner() {
    for one in [false, true] {
        let floor = || level(0.0, [0.0, 40.0], [0.0, 30.0], [35.0, 3.0, 0.0]);
        let along = || upright([20.0, 12.0], [45.0, 12.0], [40.0, 12.0], one);
        let across = || upright([22.0, -5.0], [22.0, 14.0], [22.0, 2.0], one);
        for list in [
            vec![floor(), along(), across()],
            vec![across(), floor(), along()],
            vec![along(), across(), floor()],
        ] {
            meet_as(list, false).check(&[(0, 1), (0, 2), (1, 2)], &[]);
        }
    }
}

/// A floor x and y -100..100, and an upright sheet over y = x² / 40 from x = 0 to 20, which ends within
/// it. As drawn it cuts straight on from x = 0, along y = 0. Where it may be continued it goes on as
/// the parabola it is, y = 2.5 at x = -10, to where that has turned 45 degrees, at x = -20, and straight
/// on from there to the floor's edge.
#[test]
fn a_sheet_that_may_be_continued_cuts_on_as_itself_and_then_straight() {
    let floor = || level(0.0, [-100.0, 100.0], [-100.0, 100.0], [50.0, -50.0, 0.0]);
    let bent = || {
        let mut k = Kernel::default();
        let at = |x: f64, y: f64| [-5.0, 5.0].map(|z| CPoint::new(x, y, z, NOW)).to_vec();
        let rows = vec![at(0.0, 0.0), at(10.0, 0.0), at(20.0, 10.0)];
        let knots = |d: usize| [vec![0.0; d + 1], vec![1.0; d + 1]].concat();
        let n = Net::new(rows, 2, 1, knots(2), knots(1)).unwrap();
        let s = Surface::from(BSplineSurface::from_gw_nurb(&n));
        let (b, _) = sheet_on(&mut k, s, 1e-6).unwrap();
        let keep = point([10.0, 2.5, 3.0]);
        let mut read = Drawn::read(&k, &b, &[keep], 1e-6).unwrap();
        (read.laid.one, read.straight) = (true, true);
        read
    };
    let k = Kernel::default();
    for (carried, at_10) in [(false, 0.0), (true, 2.5)] {
        let met = meet_as(vec![floor(), bent()], carried);
        let mut on: Vec<Point3> = Vec::new();
        for s in &met.curves {
            let own = &met.sheets[0].owns[s.charts[0]];
            let of = |p: &[Place; 2]| own.surface.evaluate_point(&k, own.params(p[0])).unwrap();
            on.extend(s.line.iter().map(of));
        }
        on.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert!(
            on[0].x < -100.0 + 1e-6 || on[0].y > 80.0,
            "{carried}: {:?}",
            on[0]
        );
        let i = on.iter().position(|p| p.x >= -10.0).unwrap();
        let (a, b) = (on[i - 1], on[i]);
        let y = a.y + (b.y - a.y) * (-10.0 - a.x) / (b.x - a.x);
        assert!((y - at_10).abs() < 1e-2, "{carried}: {y} at x = -10");
    }
}

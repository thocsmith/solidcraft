//! [`crate::meeting_edges_past`]: the line two surfaces meet along once each runs on past the edges
//! that face the other.

use std::f64::consts::PI;

use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
use solidcraft_geom::prelude::*;

use crate::{Body, KernelError, MeetingEdge, TrimKeep, meeting_edges, meeting_edges_past};

/// How far off its exact place a point of a curve may be: the kernel places a crossing within its
/// working tolerance of 1e-5.
const OFF: f64 = 1e-5;

/// The flat sheet at z = 0 with the outline `corners`.
fn floor(corners: &[[f64; 2]]) -> Body {
    let outer = Loop2::polygon(&corners.iter().map(|c| Vec2::new(c[0], c[1])).collect::<Vec<_>>());
    crate::patch_region(&Plane::XY, &Region2 { outer, holes: Vec::new() }).unwrap()
}

/// The flat sheet at z = 0 over x and y from `lo` to `hi`.
fn level(lo: [f64; 2], hi: [f64; 2]) -> Body {
    floor(&[lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]])
}

/// The upright sheet on x = 0 over y from `y[0]` to `y[1]` and z from `z[0]` to `z[1]`.
fn wall(y: [f64; 2], z: [f64; 2]) -> Body {
    let foot = Seg2::Line { a: Vec2::new(0.0, y[0]), b: Vec2::new(0.0, y[1]) };
    crate::extrude_sheet(&Plane::XY, &[vec![foot]], z[0], z[1]).unwrap()
}

/// The curve of `a` and `b` past their edges, asked with either first: complete, and none of it told
/// apart as an edge the first has.
fn past(what: &str, a: &Body, b: &Body) -> [Vec<MeetingEdge>; 2] {
    [(a, b, "the first first"), (b, a, "the second first")].map(|(x, y, order)| {
        let met = meeting_edges_past(x, None, y, None, 1e-3).unwrap_or_else(|e| panic!("{what}, {order}: {e}"));
        assert!(!met.cut_short, "{what}, {order}: cut short");
        assert!(met.edges.iter().all(|e| !e.on_own_edge), "{what}, {order}");
        met.edges
    })
}

/// The ends of each edge, the one with the lower (x, y, z) first, rounded for no comparison: in order.
fn spans(edges: &[MeetingEdge]) -> Vec<[Vec3; 2]> {
    let order = |p: &Vec3, q: &Vec3| {
        let near = |a: f64, b: f64| if (a - b).abs() < 1e-3 { std::cmp::Ordering::Equal } else { a.total_cmp(&b) };
        near(p.x, q.x).then(near(p.y, q.y)).then(near(p.z, q.z))
    };
    let mut out: Vec<[Vec3; 2]> = edges
        .iter()
        .map(|e| {
            let (p, q) = (*e.points.first().unwrap(), *e.points.last().unwrap());
            if order(&p, &q).is_le() { [p, q] } else { [q, p] }
        })
        .collect();
    out.sort_by(|a, b| order(&a[0], &b[0]).then(order(&a[1], &b[1])));
    out
}

/// That `a` and `b` past their edges meet along the straight lines `lines` and nothing else, in either
/// order. Each of `lines` from its lower end, in order.
fn meets_along(what: &str, a: &Body, b: &Body, lines: &[[Vec3; 2]]) {
    for (order, edges) in past(what, a, b).iter().enumerate() {
        let found = spans(edges);
        assert_eq!(found.len(), lines.len(), "{what}, order {order}: {found:?}");
        for (f, l) in found.iter().zip(lines) {
            assert!(f[0].dist(l[0]).max(f[1].dist(l[1])) < OFF, "{what}, order {order}: {f:?}, not {l:?}");
        }
        for (e, l) in edges.iter().flat_map(|e| e.points.iter().map(move |p| (e, p))).map(|(e, p)| (p, spans(std::slice::from_ref(e))[0])) {
            let ([p0, p1], whole) = (l, l[0].dist(l[1]));
            assert!(e.dist(p0) + e.dist(p1) < whole + OFF, "{what}, order {order}: {e:?} is off its line");
        }
    }
}

/// The line x = 0, z = 0 from y = `from` to `to`.
fn along_y(from: f64, to: f64) -> [Vec3; 2] {
    [Vec3::new(0.0, from, 0.0), Vec3::new(0.0, to, 0.0)]
}

/// A floor that ends at x = -5 and a wall on x = 0 that starts at z = 4 meet nowhere; continued past
/// those edges they meet along x = 0, z = 0. Where one is wider, as far as the narrower goes, its
/// sides being where it ends. The same where only one of them stops short.
#[test]
fn flat_sheets_short_of_each_other_meet_as_far_as_the_narrower_goes() {
    let (short, long) = (level([-30.0, -20.0], [-5.0, 20.0]), level([-30.0, -20.0], [5.0, 20.0]));
    assert!(meeting_edges(&short, None, &wall([-20.0, 20.0], [4.0, 24.0]), None, 1e-3).unwrap().is_empty());
    meets_along("both short", &short, &wall([-20.0, 20.0], [4.0, 24.0]), &[along_y(-20.0, 20.0)]);
    meets_along("a wider floor", &level([-30.0, -30.0], [-5.0, 30.0]), &wall([-20.0, 20.0], [4.0, 24.0]), &[along_y(-20.0, 20.0)]);
    meets_along("a wider wall", &short, &wall([-35.0, 25.0], [4.0, 24.0]), &[along_y(-20.0, 20.0)]);
    meets_along("a short floor", &short, &wall([-20.0, 20.0], [-6.0, 24.0]), &[along_y(-20.0, 20.0)]);
    meets_along("a short wall", &long, &wall([-20.0, 20.0], [4.0, 24.0]), &[along_y(-20.0, 20.0)]);
}

/// The curve is the line Mutual Trim's extend trims the same two sheets at: each trimmed sheet meets the
/// other along it.
#[test]
fn the_curve_is_where_mutual_trim_with_extend_leaves_the_two() {
    let (a, b) = (level([-30.0, -20.0], [-5.0, 20.0]), wall([-20.0, 20.0], [4.0, 24.0]));
    let keep = [Vec3::new(-20.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 14.0)].map(TrimKeep::Side);
    let (ta, tb) = crate::mutual_trim(&a, &b, keep[0], keep[1], true).unwrap();
    let trimmed = spans(&meeting_edges(&ta, None, &tb, None, 1e-3).unwrap());
    for edges in past("trimmed", &a, &b) {
        let found = spans(&edges);
        assert_eq!((found.len(), trimmed.len()), (1, 1));
        assert!(found[0][0].dist(trimmed[0][0]).max(found[0][1].dist(trimmed[0][1])) < OFF, "{found:?}, not {trimmed:?}");
    }
}

/// Two sheets that meet as they are give the curve they give without the option, whether they cross
/// or one ends on the other.
#[test]
fn sheets_that_meet_all_along_give_the_same_curve() {
    let across = level([-30.0, -20.0], [5.0, 20.0]);
    for (what, foot) in [("crossing", -6.0), ("ending on it", 0.0)] {
        let upright = wall([-20.0, 20.0], [foot, 24.0]);
        assert_eq!(spans(&meeting_edges(&across, None, &upright, None, 1e-3).unwrap()).len(), 1, "{what}");
        meets_along(what, &across, &upright, &[along_y(-20.0, 20.0)]);
    }
}

/// A floor whose far side slants across the wall, from x = 2 at y = -20 to x = -2 at y = 20, meets it
/// from y = -20 to y = 0. Past that side it meets the wall all along, and that is one curve, not the
/// part it had and the rest.
#[test]
fn a_curve_a_slanted_side_cuts_short_runs_on() {
    let slanted = floor(&[[-30.0, -20.0], [2.0, -20.0], [-2.0, 20.0], [-30.0, 20.0]]);
    let upright = wall([-20.0, 20.0], [-6.0, 24.0]);
    let as_is = spans(&meeting_edges(&slanted, None, &upright, None, 1e-3).unwrap());
    assert!(as_is.len() == 1 && as_is[0][1].dist(Vec3::ZERO) < OFF, "{as_is:?}");
    for edges in past("slanted", &slanted, &upright) {
        let found = spans(&edges);
        let [first, last] = [found[0][0], found[found.len() - 1][1]];
        assert!(first.dist(Vec3::new(0.0, -20.0, 0.0)).max(last.dist(Vec3::new(0.0, 20.0, 0.0))) < OFF, "{found:?}");
        // End to end: none of it twice, none left out.
        assert!(found.windows(2).all(|w| w[0][1].dist(w[1][0]) < OFF), "{found:?}");
    }
}

/// y = x/10 - x²/200 over x = 5…15 from z = 0 to 10, one B-spline face, or with `mirrored` the same with
/// x and y swapped. As a cubic Bézier whose x is even in its parameter the parabola is exact, so
/// continued on its own surface it stays on it.
fn bowed(mirrored: bool) -> Body {
    let (y, slope) = (|x: f64| 0.1 * x - 0.005 * x * x, |x: f64| 0.1 - 0.01 * x);
    let at = |x: f64, y: f64| if mirrored { Vec2::new(y, x) } else { Vec2::new(x, y) };
    let third = 10.0 / 3.0;
    let curve = Seg2::Cubic {
        p0: at(5.0, y(5.0)),
        p1: at(5.0 + third, y(5.0) + third * slope(5.0)),
        p2: at(15.0 - third, y(15.0) - third * slope(15.0)),
        p3: at(15.0, y(15.0)),
    };
    crate::extrude_sheet(&Plane::XY, &[vec![curve]], 0.0, 10.0).unwrap()
}

/// Two spline sheets that bow toward the z axis and stop 5 short of it meet along it, at y(0) = 0.
#[test]
fn spline_sheets_continue_on_their_own_surfaces() {
    meets_along("bowed", &bowed(false), &bowed(true), &[[Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0)]]);
}

/// An arch, the part of the cylinder of radius 10 about y above z = 5, over a floor at z = 0: both its
/// feet are continued round the cylinder, and it meets the floor along x = -10 and x = 10.
#[test]
fn an_arch_short_at_both_feet_meets_the_floor_twice() {
    // On XZ a sketch's y runs along world -z.
    let round = Seg2::Arc { center: Vec2::new(0.0, 0.0), radius: 10.0, start: -PI / 6.0, sweep: -2.0 * PI / 3.0 };
    let arch = crate::extrude_sheet(&Plane::XZ, &[vec![round]], -20.0, 20.0).unwrap();
    let line = |x: f64| [Vec3::new(x, -20.0, 0.0), Vec3::new(x, 20.0, 0.0)];
    meets_along("arch", &arch, &level([-30.0, -30.0], [30.0, 30.0]), &[line(-10.0), line(10.0)]);
}

/// A tube of radius 10 that starts at z = 5 meets the floor z = 0 in a circle: closed, of radius 10,
/// 20π long.
#[test]
fn a_tube_short_of_a_floor_meets_it_in_a_closed_circle() {
    let round = Seg2::Arc { center: Vec2::new(0.0, 0.0), radius: 10.0, start: 0.0, sweep: 2.0 * PI };
    let tube = crate::extrude_sheet(&Plane::XY, &[vec![round]], 5.0, 20.0).unwrap();
    for edges in past("tube", &tube, &level([-30.0, -30.0], [30.0, 30.0])) {
        let mut long = 0.0;
        for e in &edges {
            for p in &e.points {
                assert!((p.dist(Vec3::ZERO) - 10.0).abs().max(p.z.abs()) < OFF, "{p:?}");
            }
            long += e.points.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>();
        }
        // The points are drawn within a chord of 1e-3 of the circle: shorter than it by less than 1e-3 of it.
        assert!(long < 20.0 * PI && long > 20.0 * PI * 0.999, "{long}");
        assert!(edges[0].points[0].dist(*edges[edges.len() - 1].points.last().unwrap()) < OFF, "open");
    }
}

/// A box is met as it is, with the sheet alone continued up to its face x = 0; and one face of a box runs
/// on as a sheet of its own: its top, x = -30…-5 at z = 0, meets the wall as a floor there does.
#[test]
fn a_solid_is_met_as_it_is_and_one_face_of_it_runs_on() {
    let block = crate::box_solid(Vec3::new(0.0, -20.0, -10.0), Vec3::new(10.0, 20.0, 10.0)).unwrap();
    meets_along("a box", &level([-30.0, -10.0], [-5.0, 10.0]), &block, &[along_y(-10.0, 10.0)]);

    let step = crate::box_solid(Vec3::new(-30.0, -20.0, -8.0), Vec3::new(-5.0, 20.0, 0.0)).unwrap();
    let top = [step.face_at(Vec3::new(-15.0, 0.0, 0.0), 1e-6).unwrap()];
    let upright = wall([-20.0, 20.0], [4.0, 24.0]);
    for met in [meeting_edges_past(&step, Some(&top), &upright, None, 1e-3), meeting_edges_past(&upright, None, &step, Some(&top), 1e-3)] {
        let (found, line) = (spans(&met.unwrap().edges), along_y(-20.0, 20.0));
        assert!(found.len() == 1 && found[0][0].dist(line[0]).max(found[0][1].dist(line[1])) < OFF, "{found:?}");
    }
}

/// Sheets that never meet, however far they run on, are refused, in either order: two level ones 10
/// apart, and two tubes about one axis.
#[test]
fn parallel_sheets_are_refused() {
    let plane = |z: f64| Plane { origin: Vec3::new(0.0, 0.0, z), ..Plane::XY };
    let square = |z: f64| {
        let outer = Loop2::polygon(&[Vec2::new(0.0, 0.0), Vec2::new(20.0, 0.0), Vec2::new(20.0, 20.0), Vec2::new(0.0, 20.0)]);
        crate::patch_region(&plane(z), &Region2 { outer, holes: Vec::new() }).unwrap()
    };
    let tube = |radius: f64| {
        let round = Seg2::Arc { center: Vec2::new(0.0, 0.0), radius, start: 0.0, sweep: 2.0 * PI };
        crate::extrude_sheet(&Plane::XY, &[vec![round]], 0.0, 10.0).unwrap()
    };
    for (what, a, b) in [("level", square(0.0), square(10.0)), ("tubes", tube(5.0), tube(10.0))] {
        for (x, y) in [(&a, &b), (&b, &a)] {
            match meeting_edges_past(x, None, y, None, 1e-3) {
                Err(KernelError::Invalid(why)) => assert!(why.starts_with("the two don't meet"), "{what}: {why}"),
                other => panic!("{what}: {other:?}"),
            }
        }
    }
}

/// Two sheets of two flat faces each, over the polylines (5, 0) (10, 0) (15, 3) and (0, 5) (0, 10)
/// (3, 15), 10 high: their near faces run on to the z axis.
#[test]
fn sheets_of_several_faces_run_on_past_their_near_faces() {
    let bent = |points: [[f64; 2]; 3]| {
        let at = points.map(|p| Vec2::new(p[0], p[1]));
        crate::extrude_sheet(&Plane::XY, &[vec![Seg2::Line { a: at[0], b: at[1] }, Seg2::Line { a: at[1], b: at[2] }]], 0.0, 10.0).unwrap()
    };
    let (a, b) = (bent([[5.0, 0.0], [10.0, 0.0], [15.0, 3.0]]), bent([[0.0, 5.0], [0.0, 10.0], [3.0, 15.0]]));
    assert_eq!((a.face_count(), b.face_count()), (2, 2));
    meets_along("bent", &a, &b, &[[Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0)]]);
}

/// A floor over y = 0…10 and a wall over y = 20…30 pass beside each other: past the edges that face the
/// other they come to the same line, x = 0, z = 0, but to no point of it both have. Refused.
#[test]
fn sheets_that_pass_beside_each_other_are_refused() {
    let (a, b) = (level([-30.0, 0.0], [-5.0, 10.0]), wall([20.0, 30.0], [4.0, 24.0]));
    for (x, y) in [(&a, &b), (&b, &a)] {
        assert!(matches!(meeting_edges_past(x, None, y, None, 1e-3), Err(KernelError::Invalid(_))));
    }
}

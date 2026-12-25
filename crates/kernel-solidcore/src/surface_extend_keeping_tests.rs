use super::*;
use crate::surface_extend::{ExtendLimit, ExtendMode, ExtendOptions, extend_surface_keeping};
use crate::{SplitTool, box_solid, extrude_sheet, measure, patch_region, side_parted};
use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2};
use std::f64::consts::{FRAC_PI_2, PI};

/// The plane y = 0, x across and z up (its normal is −Y).
const FRONT: Plane = Plane { origin: Vec3::ZERO, x: Vec3::X, y: Vec3::Z };
/// The end x = 0 of [`upright`].
const END: [Vec3; 1] = [Vec3::new(0.0, 0.0, 10.0)];

/// The sheet over `points` in the plane y = 0 (x across, z up), swept over y = −80 … 80.
fn sheet(points: &[[f64; 2]]) -> Body {
    let at = |p: &[f64; 2]| Vec2::new(p[0], p[1]);
    let segs = points.windows(2).map(|w| Seg2::Line { a: at(&w[0]), b: at(&w[1]) }).collect();
    extrude_sheet(&FRONT, &[segs], -80.0, 80.0).unwrap()
}

/// A base in z = 0 up to x = 0, bending down from there along a circle of radius 50.
fn bending() -> Body {
    let flat = Seg2::Line { a: Vec2::new(-60.0, 0.0), b: Vec2::new(0.0, 0.0) };
    let bend = Seg2::Arc { center: Vec2::new(0.0, -50.0), radius: 50.0, start: FRAC_PI_2, sweep: -1.2 };
    extrude_sheet(&FRONT, &[vec![flat, bend]], -80.0, 80.0).unwrap()
}

/// An upright sheet in the plane y = 0, x = −30 … 0, over z = `foot` … `top`: 20 tall, 600.
fn upright(foot: f64, top: f64) -> Body {
    extrude_sheet(&Plane::XY, &[vec![Seg2::Line { a: Vec2::new(-30.0, 0.0), b: Vec2::new(0.0, 0.0) }]], foot, top).unwrap()
}

fn kept(b: &Body, mode: ExtendMode, limit: ExtendLimit, on: &[&Body]) -> Result<(Body, Vec<ExtendNote>)> {
    let on: Vec<(&Body, Option<usize>)> = on.iter().map(|b| (*b, None)).collect();
    extend_surface_keeping(b, &END, &ExtendOptions { mode, limit, neighbours: true, angle: 0.0 }, &on)
}

fn assert_area(b: &Body, want: f64) {
    let area = measure(b).unwrap().area;
    assert!((area - want).abs() < 1e-6 * want, "{area}, not {want}");
}

/// What [`upright`] on [`bending`] grows by over 30: 30 × 20 above z = 0, and below it
/// ∫(50 − √(50² − x²)) = 1500 − (30 · 40 + 50² asin 0.6) / 2.
fn grown_by_30() -> f64 {
    600.0 + 1500.0 - 0.5 * (1200.0 + 2500.0 * cad_geom::det::asin(0.6))
}

/// The foot follows the base down its bend, in every mode, to (30, 0, √(50² − 30²) − 50 = −10),
/// and has not left it.
#[test]
fn a_foot_follows_the_base_it_stands_on() {
    let (s, base) = (upright(0.0, 20.0), bending());
    for mode in [ExtendMode::Natural, ExtendMode::Tangent, ExtendMode::Curvature] {
        let (out, notes) = kept(&s, mode, ExtendLimit::Distance(30.0), &[&base]).unwrap();
        assert_area(&out, 600.0 + grown_by_30());
        assert_eq!((out.face_count(), notes), (1, vec![]));
        let low = Vec3::new(30.0, 0.0, -10.0);
        assert!(out.record().vertices.iter().any(|v| Vec3::from(v.point).dist(low) < 1e-6), "{mode:?}");
        assert_eq!(side_parted(&s, &END, &out, &base).unwrap(), None);
    }
}

/// A base that ends at x = 10: the foot goes on in its plane, 20 past it, which is said.
#[test]
fn past_the_end_of_the_base_its_plane_goes_on() {
    let (out, notes) = kept(&upright(0.0, 20.0), ExtendMode::Natural, ExtendLimit::Distance(30.0), &[&sheet(&[[-60.0, 0.0], [10.0, 0.0]])]).unwrap();
    assert_area(&out, 1200.0);
    let [ExtendNote::SidePastItsSheet { sheet: 0, from, turns: false, gap: false, at, by }] = notes.as_slice() else { panic!("{notes:?}") };
    assert!(from.dist(Vec3::new(10.0, 0.0, 0.0)) < 1e-6, "{notes:?}");
    assert!((by - 20.0).abs() < 1e-6 && at.dist(Vec3::new(30.0, 0.0, 0.0)) < 1e-6, "{notes:?}");
}

/// A floor rising and a roof falling by 1 in 3 from x = 0 meet at x = 30. By 12 the end is 20 − 8
/// tall: 12 · (20 + 12) / 2 = 192. Up to x = 24, a plane or a sheet there, it is 4 tall: 288. Past
/// x = 30 it is refused, whichever way it is asked for.
#[test]
fn two_sides_that_lean_together_end_where_they_are_or_are_refused_past_where_they_meet() {
    let s = upright(0.0, 20.0);
    let floor = sheet(&[[-60.0, 0.0], [0.0, 0.0], [60.0, 20.0]]);
    let roof = sheet(&[[-60.0, 20.0], [0.0, 20.0], [60.0, 0.0]]);
    let both = [&floor, &roof];
    let across = |x: f64| SplitTool::Plane(Plane { origin: Vec3::new(x, 0.0, 0.0), x: Vec3::Y, y: Vec3::Z });
    let wall = |x: f64| sheet(&[[x, -50.0], [x, 50.0]]);
    assert_area(&kept(&s, ExtendMode::Natural, ExtendLimit::Distance(12.0), &both).unwrap().0, 792.0);
    assert_area(&kept(&s, ExtendMode::Natural, ExtendLimit::UpTo(&across(24.0)), &both).unwrap().0, 888.0);
    assert_area(&kept(&s, ExtendMode::Natural, ExtendLimit::UpToBody(&wall(24.0)), &both).unwrap().0, 888.0);
    let (tool, body) = (across(40.0), wall(40.0));
    for limit in [ExtendLimit::Distance(40.0), ExtendLimit::UpTo(&tool), ExtendLimit::UpToBody(&body)] {
        let said = format!("{limit:?}");
        let why = kept(&s, ExtendMode::Natural, limit, &both).unwrap_err().to_string();
        assert!(why.contains("two sides beside"), "{said}: {why}");
    }
}

/// A quarter pipe of radius 50 about z, x = −50 … 0, 20 tall, its foot on a floor that falls by 1
/// in 2 from x = 0: 30 round, at angle φ up to 0.6, the foot is 25 sin φ down, which adds
/// 50 · ∫(20 + 25 sin φ) = 600 + 1250 (1 − cos 0.6).
#[test]
fn the_foot_of_a_curved_sheet_follows_a_floor_that_turns() {
    let arc = Seg2::Arc { center: Vec2::new(0.0, 0.0), radius: 50.0, start: PI, sweep: -FRAC_PI_2 };
    let pipe = extrude_sheet(&Plane::XY, &[vec![arc]], 0.0, 20.0).unwrap();
    let floor = sheet(&[[-60.0, 0.0], [0.0, 0.0], [60.0, -30.0]]);
    let opts = ExtendOptions { mode: ExtendMode::Natural, limit: ExtendLimit::Distance(30.0), neighbours: true, angle: 0.0 };
    let (out, notes) = extend_surface_keeping(&pipe, &[Vec3::new(0.0, 50.0, 10.0)], &opts, &[(&floor, None)]).unwrap();
    assert_area(&out, 500.0 * PI + 600.0 + 1250.0 * (1.0 - cad_geom::det::cos(0.6)));
    assert_eq!(notes, vec![]);
}

/// Two panels one above the other, sewn: past the lower one's end the upper one grows too, by
/// 30 × 20, and the foot still follows the base.
#[test]
fn a_sheet_of_two_panels_grows_whole_with_its_foot_on_the_base() {
    let panels = crate::stitch(&[&upright(0.0, 20.0), &upright(20.0, 40.0)], 0.0).unwrap();
    let (out, _) = kept(&panels, ExtendMode::Natural, ExtendLimit::Distance(30.0), &[&bending()]).unwrap();
    assert_area(&out, 1200.0 + grown_by_30() + 600.0);
    assert_eq!(out.face_count(), 2);
}

/// A base a millimetre below the foot carries no side, nor does a sheet in the upright's own
/// plane, and an extension at an angle keeps none.
#[test]
fn what_no_side_lies_on_and_an_extension_at_an_angle_are_refused() {
    let s = upright(0.0, 20.0);
    let by = || ExtendLimit::Distance(30.0);
    for (off, how) in [(sheet(&[[-60.0, -1.0], [60.0, -1.0]]), SideMeets::Not), (upright(-20.0, 0.0), SideMeets::Along)] {
        assert_eq!(side_meets(&s, &END, &off, None).unwrap(), how);
        let why = kept(&s, ExtendMode::Natural, by(), &[&off]).unwrap_err().to_string();
        assert!(why.contains("no side beside the extended edges lies on number 1"), "{why}");
    }
    assert_eq!(side_meets(&s, &END, &bending(), None).unwrap(), SideMeets::Crossing);
    let why = kept(&s, ExtendMode::Law, by(), &[&bending()]).unwrap_err().to_string();
    assert!(why.contains("at an angle"), "{why}");
}

/// With nothing to keep a side on, the option changes nothing: 600 + 30 × 20.
#[test]
fn with_nothing_to_keep_a_side_on_it_is_the_extension_without_the_option() {
    let (out, notes) = kept(&upright(0.0, 20.0), ExtendMode::Natural, ExtendLimit::Distance(30.0), &[]).unwrap();
    assert_area(&out, 1200.0);
    assert_eq!((out.edge_count(), notes), (4, vec![]));
}

/// A plate that ends at x = 10 in a skirt, straight down, leaning out by 1 in 20 (a turn of 87°) or
/// folded back under it by 30°, and a solid plate that ends there: none is followed round the turn.
/// The foot goes on in the plate's plane, 600 + 30 × 20, and it is said that the plate turned away at
/// (10, 0, 0). Past the straight skirt the foot is 20 from it at the most.
#[test]
fn a_foot_leaves_a_plate_whose_edge_turns_down_and_says_where() {
    let skirt = |x: f64| sheet(&[[-60.0, 0.0], [10.0, 0.0], [x, -20.0]]);
    let lean = 20.0 / 3.0_f64.sqrt();
    let plate = box_solid(Vec3::new(-60.0, -80.0, -20.0), Vec3::new(10.0, 80.0, 0.0)).unwrap();
    for (base, by) in [(skirt(10.0), Some(20.0)), (skirt(11.0), None), (skirt(10.0 - lean), Some(20.0)), (plate, Some(20.0))] {
        let (out, notes) = kept(&upright(0.0, 20.0), ExtendMode::Natural, ExtendLimit::Distance(30.0), &[&base]).unwrap();
        assert_area(&out, 1200.0);
        let [ExtendNote::SidePastItsSheet { sheet: 0, from, turns: true, gap: false, at, by: got }] = notes.as_slice() else { panic!("{notes:?}") };
        assert!(from.dist(Vec3::new(10.0, 0.0, 0.0)) < 1e-6 && at.dist(Vec3::new(30.0, 0.0, 0.0)) < 1e-6, "{notes:?}");
        assert!(by.is_none_or(|by| (got - by).abs() < 1e-6), "{notes:?}");
    }
}

/// A plate with a wall standing on its end x = 10, 15 tall, straight or leaning back over the plate:
/// extended by 30 the sheet would run through the wall, so it is refused, saying where. Up to the
/// straight wall it is built, 600 + 10 × 20, with nothing to say of the foot.
#[test]
fn a_sheet_is_not_run_through_a_wall_that_stands_on_its_plate() {
    let s = upright(0.0, 20.0);
    let wall = |x: f64| sheet(&[[-60.0, 0.0], [10.0, 0.0], [x, 15.0]]);
    for base in [wall(10.0), wall(5.0)] {
        let why = kept(&s, ExtendMode::Natural, ExtendLimit::Distance(30.0), &[&base]).unwrap_err().to_string();
        assert!(why.contains(&format!("at {}", Vec3::new(10.0, 0.0, 0.0))) && why.contains("turns toward the extended surface"), "{why}");
    }
    let across = SplitTool::Plane(Plane { origin: Vec3::new(10.0, 0.0, 0.0), x: Vec3::Y, y: Vec3::Z });
    let (out, notes) = kept(&s, ExtendMode::Natural, ExtendLimit::UpTo(&across), &[&wall(10.0)]).unwrap();
    assert_area(&out, 800.0);
    assert!(!notes.iter().any(|n| matches!(n, ExtendNote::SidePastItsSheet { .. })), "{notes:?}");
}

/// A sheet's foot and the base it stands on.
struct Standing {
    name: &'static str,
    base: Seg2,
    foot: Seg2,
    /// Where the foot starts and ends.
    ends: [Vec2; 2],
    /// The sheet extended by 30, up to z = 20.
    area: f64,
}

/// Bases in the plane y = 0 (x across, z up) and the foot x = −30 … 0 on each: a plane falling by 1 in
/// 10; a cylinder of radius 50 about (0, −50); and the cubic of the control heights 0, 6, −6, −12
/// over x = −60 … 60, evenly spaced, so x runs evenly along it.
fn standing() -> [Standing; 3] {
    let v = Vec2::new;
    let half = |[a, b, c, d]: [f64; 4]| {
        let (ab, bc, cd) = (0.5 * (a + b), 0.5 * (b + c), 0.5 * (c + d));
        let (l, r) = (0.5 * (ab + bc), 0.5 * (bc + cd));
        let m = 0.5 * (l + r);
        ([a, ab, l, m], [m, r, cd, d])
    };
    let heights = [0.0, 6.0, -6.0, -12.0];
    let (left, right) = half(heights);
    // its quarters over x = −30 … 0 and 0 … 30
    let (old, new) = (half(left).1, half(right).0);
    let cubic = |z: [f64; 4], x0: f64, x1: f64| {
        let at = |i: f64| x0 + (x1 - x0) * i / 3.0;
        Seg2::Cubic { p0: v(at(0.0), z[0]), p1: v(at(1.0), z[1]), p2: v(at(2.0), z[2]), p3: v(at(3.0), z[3]) }
    };
    // a cubic's mean height is the mean of its control heights
    let over = |z: [f64; 4]| 30.0 * (20.0 - z.iter().sum::<f64>() / 4.0);
    let back = cad_geom::det::asin(0.6);
    let arc = |start: f64, sweep: f64| Seg2::Arc { center: v(0.0, -50.0), radius: 50.0, start, sweep };
    [
        Standing {
            name: "plane",
            base: Seg2::Line { a: v(-60.0, 6.0), b: v(60.0, -6.0) },
            foot: Seg2::Line { a: v(-30.0, 3.0), b: v(0.0, 0.0) },
            ends: [v(-30.0, 3.0), v(0.0, 0.0)],
            area: 1200.0,
        },
        Standing {
            name: "cylinder",
            base: arc(FRAC_PI_2 + 1.2, -2.4),
            foot: arc(FRAC_PI_2 + back, -back),
            ends: [v(-30.0, -10.0), v(0.0, 0.0)],
            area: 2.0 * grown_by_30(),
        },
        Standing {
            name: "spline",
            base: cubic(heights, -60.0, 60.0),
            foot: cubic(old, -30.0, 0.0),
            ends: [v(-30.0, old[0]), v(0.0, old[3])],
            area: over(old) + over(new),
        },
    ]
}

/// What the option is for: the sheet extended by 30 with its foot kept on the base lies on it all
/// along the foot, and sewn to the half of the base in front of it the two are one body, no edge of
/// either left open along the foot. The same where the foot runs along that half's own border.
#[test]
fn a_kept_foot_lies_on_both_sheets_and_sews_to_the_base_with_no_gap() {
    for Standing { name, base, foot, ends: [a, z], area } in standing() {
        let up = |p: Vec2| Vec2::new(p.x, 20.0);
        let line = |a: Vec2, b: Vec2| Seg2::Line { a, b };
        let outer = Loop2 { segs: vec![foot, line(z, up(z)), line(up(z), up(a)), line(up(a), a)] };
        let s = patch_region(&FRONT, &Region2 { outer, holes: vec![] }).unwrap();
        let whole = extrude_sheet(&FRONT, &[vec![base.clone()]], -80.0, 80.0).unwrap();
        let front = extrude_sheet(&FRONT, &[vec![base]], 0.0, 80.0).unwrap();
        for on in [&whole, &front] {
            let (out, notes) = kept(&s, ExtendMode::Natural, ExtendLimit::Distance(30.0), &[on]).unwrap();
            assert_area(&out, area);
            assert_eq!(notes, vec![], "{name}");
            let r = out.record();
            let mut feet = 0;
            for e in 0..r.edges.len() {
                let along = points(&out, e, 31).unwrap();
                if along.iter().all(|p| p.z < 19.0)
                    && along.first().unwrap().dist(*along.last().unwrap()) > 10.0
                    && (along[0].x - along[30].x).abs() > 1.0
                {
                    feet += 1;
                    for p in along {
                        assert!(on.face_at(p, 1e-5).is_some() && out.face_at(p, 1e-5).is_some(), "{name}: {p}");
                    }
                }
            }
            assert!(feet > 0, "{name}");
            let sewn = crate::stitch(&[&front, &out], 0.0).unwrap();
            assert_eq!(sewn.face_count(), 2, "{name}");
            let r = sewn.record();
            let under = |e: usize| {
                let p = edge_middle(r, e).unwrap();
                p.y.abs() < 1e-6 && p.x > -30.0 && p.x < 30.0 && p.z < 19.0
            };
            let (open, shared): (Vec<usize>, Vec<usize>) = (0..r.edges.len()).filter(|e| under(*e)).partition(|e| r.edges[*e].uses.len() == 1);
            assert!(open.is_empty() && !shared.is_empty(), "{name}: open {open:?}, shared {shared:?}");
        }
    }
}

/// A foot on two floors: one level that ends at x = 10, one that falls by 1 in 2 from x = 0, over 60.
/// Whichever is named first, it is kept on the second, which carries it further: 1200 + 30 × 15 / 2.
/// Of a level floor to x = 10 and one to x = 60 it is kept on the longer, with nothing to say.
#[test]
fn of_two_bodies_a_side_is_kept_on_the_one_that_carries_it_furthest() {
    let s = upright(0.0, 20.0);
    let level = |to: f64| sheet(&[[-60.0, 0.0], [to, 0.0]]);
    let falling = sheet(&[[-60.0, 0.0], [0.0, 0.0], [60.0, -30.0]]);
    for (one, other, area) in [(level(10.0), falling, 1425.0), (level(10.0), level(60.0), 1200.0)] {
        for on in [[&one, &other], [&other, &one]] {
            assert_eq!(side_between(&s, &END, &on.map(|b| (b, None))).unwrap(), None);
            let (out, notes) = kept(&s, ExtendMode::Natural, ExtendLimit::Distance(30.0), &on).unwrap();
            assert_area(&out, area);
            assert_eq!(notes, vec![]);
        }
    }
}

/// A level floor and one that falls by 3 in 4 from x = 0, each going on for 60: neither is the one
/// meant, in either order. The same floor twice is one way.
#[test]
fn two_bodies_that_carry_a_side_as_far_on_different_ways_are_refused() {
    let s = upright(0.0, 20.0);
    let level = || sheet(&[[-60.0, 0.0], [60.0, 0.0]]);
    let falling = sheet(&[[-60.0, 0.0], [0.0, 0.0], [48.0, -36.0]]);
    let level_one = level();
    for on in [[&level_one, &falling], [&falling, &level_one]] {
        let Some((0, 1, at)) = side_between(&s, &END, &on.map(|b| (b, None))).unwrap() else { panic!("no choice needed") };
        assert!(at.dist(Vec3::ZERO) < 1e-9, "{at}");
        let why = kept(&s, ExtendMode::Natural, ExtendLimit::Distance(30.0), &on).unwrap_err().to_string();
        assert!(why.contains("numbers 1 and 2") && why.contains("different ways"), "{why}");
    }
    let twice = level();
    assert_area(&kept(&s, ExtendMode::Natural, ExtendLimit::Distance(30.0), &[&level_one, &twice]).unwrap().0, 1200.0);
}

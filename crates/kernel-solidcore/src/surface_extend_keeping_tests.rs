use super::*;
use crate::surface_extend::{ExtendLimit, ExtendMode, ExtendOptions, extend_surface_keeping};
use crate::{SplitTool, extrude_sheet, measure, side_parted};
use solidcore_record::{Plane, Seg2, Vec2};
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
    600.0 + 1500.0 - 0.5 * (1200.0 + 2500.0 * 0.6_f64.asin())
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
    let [ExtendNote::SidePastItsSheet { sheet: 0, at, by }] = notes.as_slice() else { panic!("{notes:?}") };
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
    assert_area(&out, 500.0 * PI + 600.0 + 1250.0 * (1.0 - 0.6_f64.cos()));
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
    for off in [sheet(&[[-60.0, -1.0], [60.0, -1.0]]), upright(-20.0, 0.0)] {
        assert!(!side_lies_on(&s, &END, &off, None).unwrap());
        let why = kept(&s, ExtendMode::Natural, by(), &[&off]).unwrap_err().to_string();
        assert!(why.contains("no side beside the extended edges lies on number 1"), "{why}");
    }
    assert!(side_lies_on(&s, &END, &bending(), None).unwrap());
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

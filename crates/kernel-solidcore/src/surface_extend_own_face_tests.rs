//! Surface Extend up to a target along part of the edge of the face beside, the target a face of
//! the same sheet among them (#38615): the face extended is cut back alone, then sewn on again.

use solidcraft_geom::prelude::*;

use crate::surface_extend::{ExtendLimit, ExtendMode, ExtendNote, ExtendOptions, extend_surface, extend_surface_noted};
use crate::{Body, SplitTool, extrude_sheet, measure, patch_region};
use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};

/// The end of the wall `B`, at x = 60.
const END: [Vec3; 1] = [Vec3::new(60.0, 0.0, 20.0)];
const FRONT: Plane = Plane { origin: Vec3::ZERO, x: Vec3::X, y: Vec3::Z };

fn flat(plane: Plane, points: &[[f64; 2]]) -> Body {
    let points: Vec<Vec2> = points.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    patch_region(&plane, &Region2 { outer: Loop2::polygon(&points), holes: vec![] }).unwrap()
}

/// The floor, 100 × 60 in z = 0.
fn floor() -> Body {
    flat(Plane::XY, &[[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]])
}

/// The wall `B`, on the floor's side y = 0 over x 0 … 60, 40 tall.
fn short_wall() -> Body {
    flat(FRONT, &[[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]])
}

/// The wall `A` on the floor's side x = 100, y 0 … 60, `tall`, its top leaning out by `lean`.
fn far_wall(tall: f64, lean: f64) -> Body {
    let up = Vec3::new(lean, 0.0, tall);
    let long = (lean * lean + tall * tall).sqrt();
    let plane = Plane { origin: Vec3::new(100.0, 0.0, 0.0), x: Vec3::Y, y: Vec3::new(up.x / long, 0.0, up.z / long) };
    flat(plane, &[[0.0, 0.0], [60.0, 0.0], [60.0, long], [0.0, long]])
}

/// The three sewn into one sheet.
fn sheet(far: &Body) -> Body {
    let s = crate::stitch(&[&floor(), far, &short_wall()], 0.0).unwrap();
    assert_eq!(s.face_count(), 3);
    s
}

fn natural(limit: ExtendLimit) -> ExtendOptions {
    ExtendOptions { mode: ExtendMode::Natural, limit, neighbours: true, angle: 0.0 }
}

/// `s` extended at `B`'s end up to its own face at `on`.
fn up_to_own(s: &Body, on: Vec3) -> (Body, Vec<ExtendNote>) {
    let face = s.face_at(on, 1e-6).unwrap();
    let tool = SplitTool::Face { body: s, face };
    extend_surface_noted(s, &END, &natural(ExtendLimit::UpTo(&tool))).unwrap()
}

/// Its area, faces, edges, and edges only one face uses.
fn counted(b: &Body) -> (f64, usize, usize, usize) {
    let r = b.record();
    (measure(b).unwrap().area, r.faces.len(), r.edges.len(), r.edges.iter().filter(|e| e.uses.len() == 1).count())
}

fn assert_counted(b: &Body, area: f64, rest: (usize, usize, usize)) {
    let (a, faces, edges, open) = counted(b);
    assert!((a - area).abs() < 1e-6 * area, "{a}, not {area}");
    assert_eq!((faces, edges, open), rest);
}

/// The issue's sheet: `B` grows to x = 100 along the floor's edge and is joined to `A`:
/// 6000 + 2400 + 4000 = 12400, three rectangles of which each two share one edge, so 9 edges, 6
/// of them open. In every mode a plane is continued as itself. Nothing is left open to say.
#[test]
fn a_wall_grows_up_to_the_other_wall_of_its_sheet_and_is_joined() {
    let s = sheet(&far_wall(40.0, 0.0));
    let (out, notes) = up_to_own(&s, Vec3::new(100.0, 30.0, 20.0));
    assert_counted(&out, 12400.0, (3, 9, 6));
    assert!(notes.is_empty(), "{notes:?}");
    let face = s.face_at(Vec3::new(100.0, 30.0, 20.0), 1e-6).unwrap();
    for mode in [ExtendMode::Tangent, ExtendMode::Curvature] {
        let tool = SplitTool::Face { body: &s, face };
        let out = extend_surface(&s, &END, &ExtendOptions { mode, ..natural(ExtendLimit::UpTo(&tool)) }).unwrap();
        assert_counted(&out, 12400.0, (3, 9, 6));
    }
}

/// A distance of 40 ends on the other wall exactly: the same sheet, joined; 39 stays 1 short of
/// it, 12360 with the floor's edge split at x = 99: 11 edges, 9 open, as before.
#[test]
fn a_distance_that_ends_on_the_other_wall_joins_it() {
    let s = sheet(&far_wall(40.0, 0.0));
    assert_counted(&extend_surface(&s, &END, &natural(ExtendLimit::Distance(40.0))).unwrap(), 12400.0, (3, 9, 6));
    assert_counted(&extend_surface(&s, &END, &natural(ExtendLimit::Distance(39.0))).unwrap(), 12360.0, (3, 11, 9));
}

/// A far wall only 30 tall: the end is sewn to it over z 0 … 30, and its last 10, past that wall's
/// edge, stays open and is said: 6000 + 1800 + 4000 = 11800; the end is two edges, so 10, 7 open.
/// One 50 tall takes the whole end, its own edge split at z = 40: 13000, 10 edges, 7 open, nothing
/// to say.
#[test]
fn an_end_taller_than_the_other_wall_is_joined_as_far_as_that_goes() {
    let (out, notes) = up_to_own(&sheet(&far_wall(30.0, 0.0)), Vec3::new(100.0, 30.0, 20.0));
    assert_counted(&out, 11800.0, (3, 10, 7));
    let [ExtendNote::EndOpen { at, open, on_face: false }] = notes.as_slice() else { panic!("{notes:?}") };
    assert!((open - 10.0).abs() < 1e-6 && at.dist(Vec3::new(100.0, 0.0, 35.0)) < 1e-6, "{notes:?}");
    let (out, notes) = up_to_own(&sheet(&far_wall(50.0, 0.0)), Vec3::new(100.0, 30.0, 20.0));
    assert_counted(&out, 13000.0, (3, 10, 7));
    assert!(notes.is_empty(), "{notes:?}");
}

/// A far wall leaning out by 30 over its 40: the end slants with it, `B` being 100 … 130 long from
/// foot to top: 40 · 115 = 4600; `A` is 60 × 50 = 3000. 13600, joined all along.
#[test]
fn an_end_slants_with_a_leaning_wall() {
    let (out, notes) = up_to_own(&sheet(&far_wall(40.0, 30.0)), Vec3::new(115.0, 30.0, 20.0));
    assert_counted(&out, 13600.0, (3, 9, 6));
    assert!(notes.is_empty(), "{notes:?}");
}

/// Up to the plane x = 80, a sheet standing there, and a whole body of that sheet, `B` stops at 80
/// with its foot sewn to the floor up to there: 6000 + 2400 + 3200 = 11600, 11 edges, 9 open.
#[test]
fn a_wall_grows_along_the_floor_up_to_any_target() {
    let s = sheet(&far_wall(40.0, 0.0));
    let stop = extrude_sheet(&Plane::XY, &[vec![Seg2::Line { a: Vec2::new(80.0, -5.0), b: Vec2::new(80.0, 5.0) }]], -5.0, 50.0).unwrap();
    let plane = SplitTool::Plane(Plane::from_normal(Vec3::new(80.0, 0.0, 0.0), Vec3::X).unwrap());
    let face = SplitTool::Face { body: &stop, face: 0 };
    for limit in [ExtendLimit::UpTo(&plane), ExtendLimit::UpTo(&face), ExtendLimit::UpToBody(&stop)] {
        assert_counted(&extend_surface(&s, &END, &natural(limit)).unwrap(), 11600.0, (3, 11, 9));
    }
}

/// Past the end of the floor's edge there is nothing to be sewn along: refused as a distance is,
/// and the sheet is not changed. A target behind the wall is never reached.
#[test]
fn a_target_past_the_floor_s_end_or_behind_is_refused() {
    let s = sheet(&far_wall(40.0, 0.0));
    let at = |x: f64| SplitTool::Plane(Plane::from_normal(Vec3::new(x, 0.0, 0.0), Vec3::X).unwrap());
    let e = extend_surface(&s, &END, &natural(ExtendLimit::UpTo(&at(110.0)))).unwrap_err().to_string();
    assert!(e.contains("past the end of the face next to it"), "{e}");
    assert!(extend_surface(&s, &END, &natural(ExtendLimit::UpTo(&at(-10.0)))).is_err());
}

/// The floor only 30 deep, the wall standing on its side y = 30, and `A` still over y 0 … 60: the
/// wall's end meets the middle of `A`, where `A` has no edge, so the wall is built up to it and not
/// joined, and its whole end, 40, is said.
#[test]
fn an_end_on_the_middle_of_the_other_wall_is_said() {
    let near = flat(Plane::XY, &[[0.0, 0.0], [100.0, 0.0], [100.0, 30.0], [0.0, 30.0]]);
    let across = Plane { origin: Vec3::new(0.0, 30.0, 0.0), ..FRONT };
    let wall = flat(across, &[[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]]);
    let s = crate::stitch(&[&near, &far_wall(40.0, 0.0), &wall], 0.0).unwrap();
    assert_eq!(s.face_count(), 3);
    let face = s.face_at(Vec3::new(100.0, 45.0, 20.0), 1e-6).unwrap();
    let tool = SplitTool::Face { body: &s, face };
    let (out, notes) = extend_surface_noted(&s, &[Vec3::new(60.0, 30.0, 20.0)], &natural(ExtendLimit::UpTo(&tool))).unwrap();
    // 3000 + 2400 + 4000; the floor 4 edges, `A` 6 (sewing splits its foot at the floor's corner
    // and its top where the wall's comes to it, both at y = 30), the wall 4, two shared
    assert_counted(&out, 9400.0, (3, 12, 10));
    let [ExtendNote::EndOpen { open, on_face: true, .. }] = notes.as_slice() else { panic!("{notes:?}") };
    assert!((open - 40.0).abs() < 1e-6, "{notes:?}");
}

/// The floor's sides x = 100 and x = 0 up to two sheets at once, at x = 110 and x = −30: the floor
/// goes over x −30 … 110, 140 × 60 = 8400, whole sheets or their faces, in either order. Of a sheet
/// at 110 and one at 120 the nearer stops it: 110 × 60 = 6600.
#[test]
fn several_targets_stop_each_edge_at_the_first_it_meets() {
    let across = |x: f64| extrude_sheet(&Plane::XY, &[vec![Seg2::Line { a: Vec2::new(x, -5.0), b: Vec2::new(x, 65.0) }]], -5.0, 5.0).unwrap();
    let (near, far, back) = (across(110.0), across(120.0), across(-30.0));
    let (right, left) = (Vec3::new(100.0, 30.0, 0.0), Vec3::new(0.0, 30.0, 0.0));
    let grown = |at: &[Vec3], targets: &[(&Body, Option<usize>)]| {
        let all = crate::extend_targets(targets).unwrap();
        assert_eq!(all.face_count(), targets.len());
        counted(&extend_surface(&floor(), at, &natural(ExtendLimit::UpToBody(&all))).unwrap()).0
    };
    for targets in [[(&near, None), (&back, None)], [(&back, Some(0)), (&near, Some(0))]] {
        assert!((grown(&[right, left], &targets) - 8400.0).abs() < 1e-6);
    }
    for targets in [[(&near, None), (&far, None)], [(&far, Some(0)), (&near, None)]] {
        assert!((grown(&[right], &targets) - 6600.0).abs() < 1e-6);
    }
    assert!(crate::extend_targets(&[]).is_err());
    assert!(crate::extend_targets(&[(&near, Some(1))]).is_err());
    assert!(crate::extend_targets(&[(&near, None); crate::MAX_EXTEND_TARGETS + 1]).is_err());
}

/// The sheets at `x` as one body, each upright over y −5 … 5 and from `z0` to `z1`, unsewn.
fn sheets(of: &[(f64, f64, f64)]) -> Body {
    let each: Vec<Body> = of
        .iter()
        .map(|&(x, z0, z1)| extrude_sheet(&Plane::XY, &[vec![Seg2::Line { a: Vec2::new(x, -5.0), b: Vec2::new(x, 5.0) }]], z0, z1).unwrap())
        .collect();
    let targets: Vec<(&Body, Option<usize>)> = each.iter().map(|b| (b, None)).collect();
    crate::extend_targets(&targets).unwrap()
}

/// `B` up to one body of two sheets: one at x = 80 over only its lower half, whose cut splits the
/// wall's foot in two, and a whole one behind it. That one at x = 110 is past the end of the
/// floor's edge, x = 100, so the outer part of the foot would overhang the floor: refused, as
/// where the foot is one edge. At x = 95 it is not: 6000 + 95 · 40 = 9800.
#[test]
fn a_side_cut_in_two_still_ends_with_the_floor_s_edge() {
    let s = crate::stitch(&[&floor(), &short_wall()], 0.0).unwrap();
    let past = sheets(&[(80.0, -5.0, 20.0), (110.0, -5.0, 50.0)]);
    let e = extend_surface(&s, &END, &natural(ExtendLimit::UpToBody(&past))).unwrap_err().to_string();
    assert!(e.contains("past the end of the face next to it"), "{e}");
    let before = sheets(&[(80.0, -5.0, 20.0), (95.0, -5.0, 50.0)]);
    let (area, faces, ..) = counted(&extend_surface(&s, &END, &natural(ExtendLimit::UpToBody(&before))).unwrap());
    assert!((area - 9800.0).abs() < 1e-6 && faces == 2, "{area} {faces}");
}

/// A tab 1 × 1 at the floor's corner goes up to the wall 99 away, seventy times its own size: the
/// floor's size sets how far it may go. 6000 + 60 + 100 = 6160.
#[test]
fn a_small_tab_reaches_across_the_sheet_it_is_on() {
    let tab = flat(FRONT, &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    let s = crate::stitch(&[&floor(), &far_wall(1.0, 0.0), &tab], 0.0).unwrap();
    let face = s.face_at(Vec3::new(100.0, 30.0, 0.5), 1e-6).unwrap();
    let tool = SplitTool::Face { body: &s, face };
    let out = extend_surface(&s, &[Vec3::new(1.0, 0.0, 0.5)], &natural(ExtendLimit::UpTo(&tool))).unwrap();
    assert_counted(&out, 6160.0, (3, 9, 6));
}

/// A ceiling at the walls' height over x 60 … 100, joined to `A`: `B`'s top runs along its edge as
/// its foot does along the floor's, and is joined to it. Up to `A`, 6000 + 2400 + 2400 + 4000 =
/// 14800: 17 edges of the four faces (`B`'s top is two, split at the ceiling's corner), 5 of them
/// shared, so 12, 7 open. By 20, to x = 80: 14000, the floor's and the ceiling's edges split there:
/// 19 edges, 4 shared, so 15, 11 open.
#[test]
fn a_top_that_runs_along_a_ceiling_is_joined_to_it() {
    let ceiling = flat(Plane { origin: Vec3::new(0.0, 0.0, 40.0), ..Plane::XY }, &[[60.0, 0.0], [100.0, 0.0], [100.0, 60.0], [60.0, 60.0]]);
    let s = crate::stitch(&[&floor(), &far_wall(40.0, 0.0), &short_wall(), &ceiling], 0.0).unwrap();
    assert_eq!(s.face_count(), 4);
    let (out, notes) = up_to_own(&s, Vec3::new(100.0, 30.0, 20.0));
    assert_counted(&out, 14800.0, (4, 12, 7));
    assert!(notes.is_empty(), "{notes:?}");
    assert_counted(&extend_surface(&s, &END, &natural(ExtendLimit::Distance(20.0))).unwrap(), 14000.0, (4, 15, 11));
}

/// The floor's side x = 100 up to a sheet at 110 that covers y −5 … 30 and a whole one at 120: the
/// stop cuts the first's slit into the floor, which is told, whichever comes first. Where the first
/// covers the whole side there is none.
#[test]
fn a_target_run_through_is_told() {
    let across = |x: f64, to: f64| extrude_sheet(&Plane::XY, &[vec![Seg2::Line { a: Vec2::new(x, -5.0), b: Vec2::new(x, to) }]], -5.0, 5.0).unwrap();
    let (part, whole, far) = (across(110.0, 30.0), across(110.0, 65.0), across(120.0, 65.0));
    let through = |targets: &[(&Body, Option<usize>)]| {
        let all = crate::extend_targets(targets).unwrap();
        let out = extend_surface(&floor(), &[Vec3::new(100.0, 30.0, 0.0)], &natural(ExtendLimit::UpToBody(&all))).unwrap();
        crate::target_run_through(&out, targets).unwrap()
    };
    assert_eq!(through(&[(&part, None), (&far, None)]), Some(0));
    assert_eq!(through(&[(&far, None), (&part, Some(0))]), Some(1));
    assert_eq!(through(&[(&whole, None), (&far, None)]), None);
}

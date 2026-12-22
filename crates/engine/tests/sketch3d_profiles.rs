//! Planar 3D sketch loops as profiles (#741): the issue's pyramid repro through the commands —
//! `sketch.inspect` lists the tilted triangles, and `surface.patch` builds them in their planes.

use serde_json::{Value, json};
use solidcraft_engine::Session;

/// Triangle area: base 20, the apex 15 above the centre: ½·20·√325.
const TRI_AREA: f64 = 180.277_563_773_199_46;

fn run(s: &mut Session, cmd: &str, params: Value) -> Value {
    s.execute(cmd, &params).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

/// The issue's repro sketch: a 20×20 square on XY with 3D lines from its corners to (0,0,15).
fn pyramid(legs: &[[[f64; 3]; 2]]) -> Session {
    let mut s = crate::session();
    run(&mut s, "sketch.create", json!({ "plane": "XY", "name": "S" }));
    run(&mut s, "sketch.rectangle.two_point", json!({ "p0": [-10.0, -10.0], "p1": [10.0, 10.0] }));
    run(&mut s, "sketch.options", json!({ "sketch": "S", "sketch_3d": true }));
    for leg in legs {
        run(&mut s, "sketch.line3d", json!({ "points": [leg[0], leg[1]] }));
    }
    run(&mut s, "sketch.finish", json!({}));
    s
}

const CORNERS: [[f64; 2]; 4] = [[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];

fn legs_to_apex() -> Vec<[[f64; 3]; 2]> {
    CORNERS.iter().map(|c| [[c[0], c[1], 0.0], [0.0, 0.0, 15.0]]).collect()
}

#[test]
fn the_issue_repro_lists_the_tilted_triangle() {
    let mut s = crate::session();
    run(&mut s, "sketch.create", json!({ "plane": "XY", "name": "S" }));
    run(&mut s, "sketch.rectangle.two_point", json!({ "p0": [-10.0, -10.0], "p1": [10.0, 10.0] }));
    run(&mut s, "sketch.options", json!({ "sketch": "S", "sketch_3d": true }));
    run(&mut s, "sketch.line3d", json!({ "points": [[-10.0, -10.0, 0.0], [0.0, 0.0, 15.0]] }));
    run(&mut s, "sketch.line3d", json!({ "points": [[10.0, -10.0, 0.0], [0.0, 0.0, 15.0]] }));
    run(&mut s, "sketch.finish", json!({}));
    let si = run(&mut s, "sketch.inspect", json!({ "sketch": "S" }));
    assert_eq!(si["profiles"].as_array().unwrap().len(), 1, "the square");
    let p3 = si["profiles_3d"].as_array().unwrap();
    assert_eq!(p3.len(), 1, "the triangle is listed: {si}");
    assert!((p3[0]["area_mm2"].as_f64().unwrap() - TRI_AREA).abs() < 1e-6);
    // The plane holds the apex and one outline edge: its normal is horizontal-ish and tilted.
    let normal = p3[0]["plane"]["normal"].as_array().unwrap().clone();
    let n: Vec<f64> = normal.iter().map(|v| v.as_f64().unwrap()).collect();
    assert!((n.iter().map(|x| x * x).sum::<f64>() - 1.0).abs() < 1e-9, "unit normal: {n:?}");
}

#[test]
fn patching_the_pyramid_sides_builds_four_faces_in_their_planes() {
    let legs = legs_to_apex();
    let mut s = pyramid(&legs);
    let si = run(&mut s, "sketch.inspect", json!({ "sketch": "S" }));
    assert_eq!(si["profiles_3d"].as_array().unwrap().len(), 4);
    let out = run(&mut s, "surface.patch", json!({ "sketch": "S", "profiles_3d": [0, 1, 2, 3] }));
    assert_eq!(out["bodies"].as_array().unwrap().len(), 4, "{out}");
    let m = run(&mut s, "inspect.measure", json!({}));
    let areas: Vec<f64> = m["bodies"].as_array().unwrap().iter().map(|b| b["area_mm2"].as_f64().unwrap()).collect();
    assert_eq!(areas.len(), 4, "{m}");
    for a in &areas {
        assert!((a - TRI_AREA).abs() < 1e-4, "each side is the triangle: {areas:?}");
    }
}

#[test]
fn a_3d_loop_patch_leaves_the_sketch_plane_profiles_alone() {
    // Only one of the four sides is patched: the square (a 2D profile) must not be patched too.
    let legs = legs_to_apex();
    let mut s = pyramid(&legs);
    let out = run(&mut s, "surface.patch", json!({ "sketch": "S", "profiles_3d": [0] }));
    assert_eq!(out["bodies"].as_array().unwrap().len(), 1, "{out}");
    let m = run(&mut s, "inspect.measure", json!({}));
    assert_eq!(m["body_count"].as_u64().unwrap(), 1);
}

#[test]
fn a_sketch_with_only_3d_loops_patches() {
    // A tilted square drawn entirely with 3D lines (no in-plane curves at all): the sketch has
    // no 2D profiles, and its one 3D loop patches.
    let corners = [[-6.0, -6.0, 0.0], [6.0, -6.0, 4.0], [6.0, 6.0, 4.0], [-6.0, 6.0, 0.0]];
    let mut s = crate::session();
    run(&mut s, "sketch.create", json!({ "plane": "XY", "name": "T" }));
    run(&mut s, "sketch.options", json!({ "sketch": "T", "sketch_3d": true }));
    for k in 0..4 {
        run(&mut s, "sketch.line3d", json!({ "points": [corners[k], corners[(k + 1) % 4]] }));
    }
    run(&mut s, "sketch.finish", json!({}));
    let si = run(&mut s, "sketch.inspect", json!({ "sketch": "T" }));
    assert_eq!(si["profiles"].as_array().unwrap().len(), 0);
    assert_eq!(si["profiles_3d"].as_array().unwrap().len(), 1);
    let out = run(&mut s, "surface.patch", json!({ "sketch": "T", "profiles_3d": [0] }));
    assert_eq!(out["bodies"].as_array().unwrap().len(), 1, "{out}");
    // The tilted square: sides 12 and √(12²+4²) → area 12·√160.
    let m = run(&mut s, "inspect.measure", json!({}));
    let area = m["total"]["area_mm2"].as_f64().unwrap();
    assert!((area - 12.0 * 160.0f64.sqrt()).abs() < 1e-4, "{area}");
}

#[test]
fn a_missing_3d_profile_index_is_refused() {
    let legs = legs_to_apex();
    let mut s = pyramid(&legs);
    let err = s.execute("surface.patch", &json!({ "sketch": "S", "profiles_3d": [9] })).unwrap_err();
    assert!(err.to_string().contains("profile"), "{err}");
}

/// A 3D sketch with one 3D polyline through `points` (a 3D line between each two in turn).
fn sketch_3d(points: &[[f64; 3]]) -> Session {
    let mut s = crate::session();
    run(&mut s, "sketch.create3d", json!({ "name": "A" }));
    run(&mut s, "sketch.line3d", json!({ "points": points }));
    run(&mut s, "sketch.finish", json!({}));
    s
}

#[test]
fn the_issue_saddle_loop_lists_after_the_planar_loops_and_patches_with_one_face() {
    // #34059: a 20 mm square whose corners rise and fall 4 mm in turn lies in no plane.
    let mut s = sketch_3d(&[[0.0, 0.0, 0.0], [20.0, 0.0, 4.0], [20.0, 20.0, 0.0], [0.0, 20.0, 4.0], [0.0, 0.0, 0.0]]);
    let si = run(&mut s, "sketch.inspect", json!({ "sketch": "A" }));
    let p3 = si["profiles_3d"].as_array().unwrap();
    assert_eq!(p3.len(), 1, "{si}");
    assert_eq!((p3[0]["index"].as_u64(), p3[0]["planar"].as_bool()), (Some(0), Some(false)));
    assert_eq!(p3[0]["curves"].as_array().unwrap().len(), 4);
    let out = run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0], "body_name": "P" }));
    assert_eq!(out["bodies"].as_array().unwrap().len(), 1, "{out}");
    let m = run(&mut s, "inspect.measure", json!({}));
    let body = &m["bodies"][0];
    assert_eq!((body["faces"].as_u64(), body["kernel"]["edges"].as_u64()), (Some(1), Some(4)), "{m}");
    // Between the lowest and highest corners, to the fill's tolerance (10⁻⁶ of the corners'
    // ball, 28.6 mm across: 2.9·10⁻⁵ mm).
    let z = |end: &str| body["bbox"][end][2].as_f64().unwrap();
    assert!(z("min") >= -3e-5 && z("max") <= 4.0 + 3e-5, "{m}");
}

#[test]
fn the_issue_five_curve_loop_patches_with_one_face() {
    let mut s = sketch_3d(&[[0.0, 0.0, 0.0], [20.0, 0.0, 4.0], [25.0, 12.0, 0.0], [10.0, 22.0, 4.0], [-4.0, 12.0, 0.0], [0.0, 0.0, 0.0]]);
    let out = run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    assert_eq!(out["bodies"].as_array().unwrap().len(), 1, "{out}");
    let m = run(&mut s, "inspect.measure", json!({}));
    assert_eq!((m["bodies"][0]["faces"].as_u64(), m["bodies"][0]["kernel"]["edges"].as_u64()), (Some(1), Some(5)), "{m}");
    // Between its lowest and highest corners (z 0 and 4), to the fill's tolerance.
    let z = |end: &str| m["bodies"][0]["bbox"][end][2].as_f64().unwrap();
    assert!(z("min") >= -4e-5 && z("max") <= 4.0 + 4e-5, "{m}");
}

#[test]
fn a_planar_loop_keeps_its_index_and_a_loop_in_no_plane_follows_it() {
    // The tilted square of `a_sketch_with_only_3d_loops_patches` and, apart from it, the saddle:
    // the planar loop is index 0 and patches as before; the saddle is index 1.
    let mut s = crate::session();
    run(&mut s, "sketch.create3d", json!({ "name": "A" }));
    run(&mut s, "sketch.line3d", json!({ "points": [[50.0, 0.0, 0.0], [70.0, 0.0, 4.0], [70.0, 20.0, 0.0], [50.0, 20.0, 4.0], [50.0, 0.0, 0.0]] }));
    run(&mut s, "sketch.line3d", json!({ "points": [[-6.0, -6.0, 0.0], [6.0, -6.0, 4.0], [6.0, 6.0, 4.0], [-6.0, 6.0, 0.0], [-6.0, -6.0, 0.0]] }));
    run(&mut s, "sketch.finish", json!({}));
    let si = run(&mut s, "sketch.inspect", json!({ "sketch": "A" }));
    let p3 = si["profiles_3d"].as_array().unwrap();
    assert_eq!(p3.len(), 2, "{si}");
    assert!(p3[0]["area_mm2"].is_number() && p3[1]["planar"] == json!(false), "{si}");
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    let area = run(&mut s, "inspect.measure", json!({}))["total"]["area_mm2"].as_f64().unwrap();
    assert!((area - 12.0 * 160.0f64.sqrt()).abs() < 1e-4, "the tilted square, as before: {area}");
    let out = run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [1] }));
    assert_eq!(out["created_bodies"].as_array().unwrap().len(), 1, "{out}");
    let err = s.execute("surface.patch", &json!({ "sketch": "A", "profiles_3d": [2] })).unwrap_err();
    assert!(err.to_string().contains("has no 3D profile 2"), "{err}");
}

#[test]
fn a_3d_line_hanging_off_the_saddle_leaves_the_loop_as_it_is() {
    // The saddle and a 3D line from one of its corners away: the loop is still the four lines.
    let mut s = crate::session();
    run(&mut s, "sketch.create3d", json!({ "name": "A" }));
    run(&mut s, "sketch.line3d", json!({ "points": [[0.0, 0.0, 0.0], [20.0, 0.0, 4.0], [20.0, 20.0, 0.0], [0.0, 20.0, 4.0], [0.0, 0.0, 0.0]] }));
    run(&mut s, "sketch.line3d", json!({ "points": [[20.0, 20.0, 0.0], [30.0, 30.0, 9.0]] }));
    run(&mut s, "sketch.finish", json!({}));
    let si = run(&mut s, "sketch.inspect", json!({ "sketch": "A" }));
    assert_eq!(si["profiles_3d"][0]["curves"].as_array().map(Vec::len), Some(4), "{si}");
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    let m = run(&mut s, "inspect.measure", json!({}));
    assert_eq!((m["bodies"][0]["faces"].as_u64(), m["bodies"][0]["kernel"]["edges"].as_u64()), (Some(1), Some(4)), "{m}");
}

/// The one body's area and its kernel edge count.
fn patched(s: &mut Session) -> (f64, u64) {
    let m = run(s, "inspect.measure", json!({}));
    let body = &m["bodies"][0];
    (body["area_mm2"].as_f64().unwrap(), body["kernel"]["edges"].as_u64().unwrap())
}

/// A circle of radius 10 drawn as two exact 3D arcs was patched as the polygon of the arcs'
/// display samples, 224 straight edges and 314.1181 mm² (#32991): the loop takes the arcs
/// themselves, and the patch is the disc, 100π, bounded by the two arcs.
#[test]
fn a_circle_of_two_3d_arcs_patches_as_the_exact_disc() {
    let disc = 100.0 * std::f64::consts::PI;
    let mut s = crate::session();
    run(&mut s, "sketch.create3d", json!({ "name": "A" }));
    run(&mut s, "sketch.arc3d", json!({ "start": [10, 0, 0], "through": [0, 10, 0], "end": [-10, 0, 0] }));
    run(&mut s, "sketch.arc3d", json!({ "start": [-10, 0, 0], "through": [0, -10, 0], "end": [10, 0, 0] }));
    run(&mut s, "sketch.finish", json!({}));
    let si = run(&mut s, "sketch.inspect", json!({ "sketch": "A" }));
    let p3 = si["profiles_3d"].as_array().unwrap();
    assert_eq!(p3.len(), 1, "{si}");
    assert!((p3[0]["area_mm2"].as_f64().unwrap() - disc).abs() < 1e-9, "{si}");
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0], "body_name": "P" }));
    let (area, edges) = patched(&mut s);
    assert!((area - disc).abs() < 1e-9, "{area}");
    assert_eq!(edges, 2, "the two arcs");
}

/// An exact arc closed by a 3D line, in a plane that is not the sketch's, drawn either way
/// round and either way up: the half disc, 50π, bounded by the arc and the line.
#[test]
fn a_3d_arc_closed_by_a_line_patches_as_the_exact_half_disc() {
    let half = 50.0 * std::f64::consts::PI;
    // The arc from one end over `top` to the other, in the plane through the x axis and `top`.
    for (from, top) in [(10.0, [0.0, 0.0, 10.0]), (-10.0, [0.0, 0.0, 10.0]), (10.0, [0.0, 6.0, -8.0]), (-10.0, [0.0, 6.0, -8.0])] {
        let mut s = crate::session();
        run(&mut s, "sketch.create3d", json!({ "name": "H" }));
        run(&mut s, "sketch.arc3d", json!({ "start": [from, 0, 0], "through": top, "end": [-from, 0, 0] }));
        run(&mut s, "sketch.line3d", json!({ "points": [[-from, 0, 0], [from, 0, 0]] }));
        run(&mut s, "sketch.finish", json!({}));
        let si = run(&mut s, "sketch.inspect", json!({ "sketch": "H" }));
        assert_eq!(si["profiles_3d"].as_array().unwrap().len(), 1, "from {from} over {top:?}: {si}");
        run(&mut s, "surface.patch", json!({ "sketch": "H", "profiles_3d": [0] }));
        let (area, edges) = patched(&mut s);
        assert!((area - half).abs() < 1e-9, "from {from} over {top:?}: {area}");
        assert_eq!(edges, 2, "from {from} over {top:?}: the arc and the line");
    }
}

/// `arc-loop-patch-0.64.0.sc` was saved by the SolidCraft 0.64.0 release CLI from the two-arc
/// circle above, patched as the polygon of the arcs' samples (#32991). Opened now, the rebuild
/// says the patch came out differently and keeps it as saved; Undo shows it rebuilt, the disc.
#[test]
fn a_3d_arc_loop_patched_by_0_64_0_says_it_came_out_differently() {
    let disc = 100.0 * std::f64::consts::PI;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/arc-loop-patch-0.64.0.sc");
    let mut opened = crate::session();
    opened.open_stale = Some(Box::new(|_| panic!("nothing view-only is shown")));
    run(&mut opened, "doc.open", json!({ "path": path }));
    let (saved, edges) = patched(&mut opened);
    assert!((saved - 314.118_070_289_732).abs() < 1e-6 && edges == 224, "shown as 0.64.0 saved it at first: {saved}, {edges} edges");
    let said = opened.settle_recheck(true).join(" ");
    assert!(said.contains("P came out differently"), "{said}");
    let (kept, edges) = patched(&mut opened);
    assert!((kept - saved).abs() < 1e-9 && edges == 224, "kept as saved: {kept}, {edges} edges");
    run(&mut opened, "edit.undo", json!({}));
    let (rebuilt, edges) = patched(&mut opened);
    assert!((rebuilt - disc).abs() < 1e-9 && edges == 2, "{rebuilt}, {edges} edges");
}

/// The saddle of the issue (#34059) as a closed ring of points.
const SADDLE: [[f64; 3]; 5] = [[0.0, 0.0, 0.0], [20.0, 0.0, 4.0], [20.0, 20.0, 0.0], [0.0, 20.0, 4.0], [0.0, 0.0, 0.0]];

/// A flat right triangle of 3D lines apart from the saddle, 10 mm along x and 10 up: 50 mm².
const TRIANGLE: [[f64; 3]; 4] = [[40.0, 0.0, 0.0], [50.0, 0.0, 0.0], [40.0, 0.0, 10.0], [40.0, 0.0, 0.0]];

/// Runs `edits` in sketch A, then rebuilds the design to its end.
fn edit_a(s: &mut Session, edits: &[(&str, Value)]) {
    run(s, "sketch.edit", json!({ "sketch": "A" }));
    for (cmd, params) in edits {
        run(s, cmd, params.clone());
    }
    run(s, "sketch.finish", json!({}));
    run(s, "timeline.rollback", json!({}));
}

/// The curves of loop `i` of sketch A's `profiles_3d`, and whether it is a planar loop.
fn loop_of_a(s: &mut Session, i: usize) -> (Vec<String>, bool) {
    let si = run(s, "sketch.inspect", json!({ "sketch": "A" }));
    let l = &si["profiles_3d"][i];
    let curves = l["curves"].as_array().unwrap_or_else(|| panic!("no loop {i}: {si}"));
    (curves.iter().map(|c| c.as_str().unwrap().to_string()).collect(), l["planar"] != json!(false))
}

/// Why the design's last feature does not build, if it does not.
fn last_error(s: &Session) -> Option<String> {
    let id = s.doc.features.last().unwrap().id;
    s.model.result(id).and_then(|r| r.error.clone())
}

/// The saved 3D loops of the design's last feature, a Patch: by index, and by their curves.
fn saved_loops(s: &Session) -> (Vec<usize>, Vec<Vec<String>>) {
    match &s.doc.features.last().unwrap().kind {
        solidcraft_doc::FeatureKind::Patch { profiles_3d, loops_3d, .. } => (profiles_3d.clone(), loops_3d.clone()),
        other => panic!("{other:?}"),
    }
}

/// A patched loop that lies in no plane is that loop however the sketch's list is numbered: a flat
/// triangle drawn after the patch takes its index 0, one drawn before the saddle and deleted after
/// the patch gives it index 0 back, and the patch keeps its four edges and its area both times,
/// saved and reopened too. Before, the patch turned into the triangle, or failed.
#[test]
fn a_patched_saddle_stays_the_saddle_when_a_flat_triangle_is_drawn_or_deleted() {
    let mut s = sketch_3d(&SADDLE);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    let (area, edges) = patched(&mut s);
    // The fill lies over the 20 mm square, and slopes.
    assert!(area > 400.0 && edges == 4, "{area}, {edges} edges");
    let (saddle, _) = loop_of_a(&mut s, 0);
    assert_eq!(saved_loops(&s), (Vec::new(), vec![saddle.clone()]), "kept by its curves");
    edit_a(&mut s, &[("sketch.line3d", json!({ "points": TRIANGLE }))]);
    assert!(loop_of_a(&mut s, 0).1, "the triangle is loop 0 now");
    assert_eq!(loop_of_a(&mut s, 1), (saddle, false));
    assert_eq!(last_error(&s), None);
    let (now, edges) = patched(&mut s);
    assert!((now - area).abs() < 1e-9 && edges == 4, "the saddle still: {now} vs {area}, {edges} edges");
    let mut again = crate::session_new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
    assert_eq!(saved_loops(&again), saved_loops(&s));
    let (now, edges) = patched(&mut again);
    assert!((now - area).abs() < 1e-9 && edges == 4, "reopened: {now} vs {area}, {edges} edges");

    // The triangle first: the saddle is loop 1 when it is patched, and loop 0 after.
    let mut s = sketch_3d(&TRIANGLE);
    edit_a(&mut s, &[("sketch.line3d", json!({ "points": SADDLE }))]);
    let (triangle, flat) = loop_of_a(&mut s, 0);
    assert!(flat);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [1] }));
    let (was, edges) = patched(&mut s);
    assert!((was - area).abs() < 1e-9 && edges == 4, "{was} vs {area}, {edges} edges");
    edit_a(&mut s, &[("sketch.delete", json!({ "entities": triangle }))]);
    assert!(!loop_of_a(&mut s, 0).1, "the saddle is loop 0 now");
    assert_eq!(last_error(&s), None);
    let (now, edges) = patched(&mut s);
    assert!((now - area).abs() < 1e-9 && edges == 4, "{now} vs {area}, {edges} edges");
}

/// Both kinds in one patch: the planar loop is saved by its index, as before, and the other by its
/// curves, whichever is picked first; the patches come planar loop first.
#[test]
fn a_patch_of_both_kinds_saves_the_planar_loop_by_index_and_the_other_by_its_curves() {
    let mut s = sketch_3d(&SADDLE);
    edit_a(&mut s, &[("sketch.line3d", json!({ "points": TRIANGLE }))]);
    let (saddle, _) = loop_of_a(&mut s, 1);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [1, 0] }));
    assert_eq!(saved_loops(&s), (vec![0], vec![saddle]));
    let m = run(&mut s, "inspect.measure", json!({}));
    let area = |i: usize| m["bodies"][i]["area_mm2"].as_f64().unwrap();
    assert!((area(0) - 50.0).abs() < 1e-9 && area(1) > 400.0, "{m}");
}

/// A curve of the patched loop taken away, or drawn again as a new curve, is refused by name with
/// what to do about it, and never read as another loop; picking the loop again builds it.
#[test]
fn a_patched_saddle_with_a_curve_gone_is_refused_by_name() {
    let mut s = sketch_3d(&SADDLE);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    let (area, _) = patched(&mut s);
    let (saddle, _) = loop_of_a(&mut s, 0);
    // A flat triangle stands by to be taken for it.
    edit_a(&mut s, &[("sketch.line3d", json!({ "points": TRIANGLE })), ("sketch.delete", json!({ "entities": [saddle[1]] }))]);
    let refused = |s: &Session| {
        let e = last_error(s).expect("the patch is refused");
        assert!(e.contains(&saddle.join(", ")) && e.contains("pick the patch's loop again"), "{e}");
    };
    refused(&s);
    // The same line drawn again is another curve: the loop closes, but it is not the one picked.
    edit_a(&mut s, &[("sketch.line3d", json!({ "points": [SADDLE[1], SADDLE[2]] }))]);
    let (redrawn, flat) = loop_of_a(&mut s, 1);
    assert!(!flat && redrawn.len() == 4 && !redrawn.contains(&saddle[1]), "{redrawn:?}");
    refused(&s);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [1], "body_name": "Again" }));
    assert_eq!(last_error(&s), None);
    let m = run(&mut s, "inspect.measure", json!({ "bodies": ["Again"] }));
    assert!((m["bodies"][0]["area_mm2"].as_f64().unwrap() - area).abs() < 1e-9, "{m}");
}

/// A curve of the patched loop split in two is followed as both pieces, as a sheet drawn along
/// curves follows them: the patch has five edges, still between the saddle's lowest and highest
/// corners (z 0 and 4, to the fill's tolerance of 2.9·10⁻⁵ mm). The loop is the same in space, so
/// the area is the same but for how the fill samples its sides: closer than to another surface on
/// the loop, Boundary's Coons patch, whose area is 0.008 mm² less. A third curve joining the
/// loop's corner leaves no loop that is the patch's own, and is refused.
#[test]
fn a_patched_saddle_follows_a_split_curve() {
    let mut s = sketch_3d(&SADDLE);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    let (area, _) = patched(&mut s);
    let (saddle, _) = loop_of_a(&mut s, 0);
    // The first line runs over (10, 0) on the sketch's plane.
    edit_a(&mut s, &[("sketch.break", json!({ "curve": saddle[0], "points": [[10.0, 0.0]] }))]);
    assert_eq!(last_error(&s), None);
    assert_eq!(saved_loops(&s).1[0].len(), 5, "{:?}", saved_loops(&s));
    let (now, edges) = patched(&mut s);
    assert!((now - area).abs() < 0.008 && edges == 5, "{now} vs {area}, {edges} edges");
    let m = run(&mut s, "inspect.measure", json!({}));
    let z = |end: &str| m["bodies"][0]["bbox"][end][2].as_f64().unwrap();
    assert!(z("min") >= -3e-5 && z("max") <= 4.0 + 3e-5, "{m}");
    edit_a(&mut s, &[("sketch.line3d", json!({ "points": [SADDLE[0], SADDLE[2]] }))]);
    let e = last_error(&s).expect("no loop is the patch's own");
    assert!(e.contains("another curve joins them"), "{e}");
}

/// The saddle's two high corners moved down into the plane of the others: the same four curves
/// now close a planar loop, and the patch is the flat 20 mm square, 400 mm².
#[test]
fn a_patched_saddle_moved_into_a_plane_is_that_plane() {
    let mut s = sketch_3d(&SADDLE);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    let (saddle, _) = loop_of_a(&mut s, 0);
    let down = |wire: &str, to: [f64; 3]| ("sketch.move3d", json!({ "wire": wire, "index": 1, "to": to }));
    edit_a(&mut s, &[down(&saddle[0], [20.0, 0.0, 0.0]), down(&saddle[2], [0.0, 20.0, 0.0])]);
    assert!(loop_of_a(&mut s, 0).1, "a planar loop now");
    assert_eq!(last_error(&s), None);
    let (area, edges) = patched(&mut s);
    assert!((area - 400.0).abs() < 1e-6 && edges == 4, "{area}, {edges} edges");
}

/// The saddle drawn in a component that is then placed by (x, y, z) → (20 − y, 30 + x, 40 + z), and
/// patched from the design's root: the patch lies on the loop where it is shown, x 0…20, y 30…50
/// and z 40…44, to the fill's tolerance.
#[test]
fn a_saddle_in_a_moved_component_is_patched_where_it_is_shown() {
    let mut s = crate::session();
    let c = run(&mut s, "component.create", json!({ "name": "Part", "grounded": false }));
    let (component, occurrence) = (c["component"].clone(), c["occurrence"].clone());
    run(&mut s, "component.activate", json!({ "component": component }));
    run(&mut s, "sketch.create3d", json!({ "name": "A" }));
    run(&mut s, "sketch.line3d", json!({ "points": SADDLE }));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "component.activate", json!({ "component": "root" }));
    run(&mut s, "occurrence.move", json!({ "occurrence": occurrence, "axis": [0, 0, 1], "angle": "90 deg", "translate": [20, 30, 40] }));
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    assert_eq!(last_error(&s), None);
    let m = run(&mut s, "inspect.measure", json!({}));
    let bbox = &m["bodies"][0]["bbox"];
    for (end, corner) in [("min", [0.0, 30.0, 40.0]), ("max", [20.0, 50.0, 44.0])] {
        for (k, want) in corner.iter().enumerate() {
            let got = bbox[end][k].as_f64().unwrap();
            assert!((got - want).abs() < 4e-5, "{end} {k}: {got} vs {want}: {m}");
        }
    }
}

/// A planar loop is still saved by its index, and an index is only ever a planar loop's: the
/// tilted square bent out of its plane after it was patched is refused, as before, and says why.
#[test]
fn a_planar_loop_bent_after_it_was_patched_is_refused() {
    let square = [[-6.0, -6.0, 0.0], [6.0, -6.0, 4.0], [6.0, 6.0, 4.0], [-6.0, 6.0, 0.0], [-6.0, -6.0, 0.0]];
    let mut s = sketch_3d(&square);
    run(&mut s, "surface.patch", json!({ "sketch": "A", "profiles_3d": [0] }));
    assert_eq!(saved_loops(&s), (vec![0], Vec::new()));
    let (curves, _) = loop_of_a(&mut s, 0);
    edit_a(&mut s, &[("sketch.move3d", json!({ "wire": curves[0], "index": 1, "by": [0.0, 0.0, 3.0] }))]);
    assert!(!loop_of_a(&mut s, 0).1, "in no plane now");
    let e = last_error(&s).expect("refused");
    assert!(e.contains("has no 3D profile 0 that lies in a plane any more"), "{e}");
}

/// `patch-planar-3d-loop-0.69.0.sc` was saved by the 0.69.0 release CLI: a 3D sketch with a saddle
/// (which that release does not list) and a tilted square, 12 by √(12² + 4²), patched as planar
/// loop 0. It opens and builds as it did, its loop still saved by index, and nothing is said to
/// have come out differently.
#[test]
fn a_planar_3d_loop_patched_by_0_69_0_opens_and_builds_as_before() {
    let square = 12.0 * 160.0f64.sqrt();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/patch-planar-3d-loop-0.69.0.sc");
    let mut opened = crate::session();
    opened.open_stale = Some(Box::new(|_| panic!("nothing view-only is shown")));
    run(&mut opened, "doc.open", json!({ "path": path }));
    let said = opened.settle_recheck(true).join(" ");
    assert!(!said.contains("came out differently"), "{said}");
    assert_eq!(last_error(&opened), None);
    assert_eq!(saved_loops(&opened), (vec![0], Vec::new()));
    let (area, edges) = patched(&mut opened);
    assert!((area - square).abs() < 1e-9 && edges == 4, "{area} vs {square}, {edges} edges");
    let mut rebuilt = crate::session_new(solidcraft_doc::Document::from_json(&opened.doc.to_json()).unwrap());
    let (area, edges) = patched(&mut rebuilt);
    assert!((area - square).abs() < 1e-9 && edges == 4, "rebuilt: {area} vs {square}, {edges} edges");
}

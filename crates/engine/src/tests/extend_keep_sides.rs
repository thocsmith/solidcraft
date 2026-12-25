//! Surface Extend's `keep_sides`: a side beside the extended edge stays on the sheet it lies on, or in
//! the plane that cut it (#37159).

use super::*;

/// The radius of the arch `Base`: (50² + 8²) / 16.
const R: f64 = 160.25;

/// `Base`, an arch over x −50 … 50 whose top is at z = 0, of radius [`R`], over y −50 … 50, and `Fin`,
/// upright on y = 0 over x −40 … 0 up to z = 40, trimmed to `Base`.
fn fin_on_an_arch() -> Session {
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane": "XZ", "offset": -50, "name": "B"}));
    run(&mut s, "sketch.arc.three_point", json!({"start": [-50, 8], "through": [0, 0], "end": [50, 8]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.extrude", json!({"sketch": "B", "curves": ["a1"], "distance": 100, "body_name": "Base"}));
    upright(&mut s, "Fin", [[-40, 0], [0, 0]], -15, 55);
    run(&mut s, "surface.trim", json!({"body": "Fin", "tool": {"body": "Base"}, "keep": [-20, 0, 20]}));
    s
}

/// The sheet `name` over the line `points` in plan, `tall` from z = `from`.
fn upright(s: &mut Session, name: &str, points: [[i64; 2]; 2], from: i64, tall: i64) {
    let sketch = format!("{name} sketch");
    run(s, "sketch.create", json!({"plane": "XY", "offset": from, "name": sketch}));
    run(s, "sketch.line", json!({"points": points, "ids": ["l"]}));
    run(s, "sketch.finish", json!({}));
    run(s, "surface.extrude", json!({"sketch": sketch, "curves": ["l"], "distance": tall, "body_name": name}));
}

fn by_30(keep_sides: Value) -> Value {
    json!({"body": "Fin", "edges": [[0, 0, 20]], "distance": 30, "keep_sides": keep_sides})
}

fn area(s: &mut Session, name: &str) -> f64 {
    run(s, "inspect.measure", json!({"bodies": [name]}))["bodies"][0]["area_mm2"].as_f64().unwrap()
}

/// `Fin`'s area over x 0 … `x` on either side of the arch's top: 40 x above z = 0, and
/// ∫(R − √(R² − x²)) below it.
fn over(x: f64) -> f64 {
    (40.0 + R) * x - 0.5 * (x * (R * R - x * x).sqrt() + R * R * cad_geom::det::asin(x / R))
}

/// Extended by 30 the fin's foot follows the arch, found by itself or named, to
/// z = √(R² − 30²) − R = −2.833, and nothing is said of a side that left it. The design opened again
/// says the same.
#[test]
fn a_fin_extended_on_its_arch_stays_on_it() {
    for sides in [json!(true), json!([{"body": "Base"}]), json!([{"body": "Base", "point": [40, 0, -5.0725]}])] {
        let mut s = fin_on_an_arch();
        let r = run(&mut s, "surface.extend", by_30(sides.clone()));
        assert!(r["warning"].is_null(), "{sides}: {r}");
        let want = over(40.0) + over(30.0);
        assert!((area(&mut s, "Fin") - want).abs() < 1e-3, "{sides}: {}, not {want}", area(&mut s, "Fin"));
        let mut cold = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
        assert!((area(&mut cold, "Fin") - want).abs() < 1e-3, "{sides}");
    }
}

/// Without the option, or with it false, the extension is the plain one, 30 × 40, saved without a word
/// of it; found by itself, the arch is saved by its name.
#[test]
fn the_option_is_off_unless_asked_for_and_saves_what_it_found() {
    for (sides, saved) in [(Value::Null, None), (json!(false), None), (json!(true), Some(json!([{"body": "Base"}])))] {
        let mut s = fin_on_an_arch();
        run(&mut s, "surface.extend", by_30(sides.clone()));
        let kind = serde_json::to_value(&s.doc.features.last().unwrap().kind).unwrap();
        assert_eq!(kind.get("keep_sides"), saved.as_ref(), "{sides}");
        if saved.is_none() {
            let got = area(&mut s, "Fin");
            assert!((got - over(40.0) - 1200.0).abs() < 1e-3, "{sides}: {got}");
        }
    }
}

/// Up to an upright sheet at x = 30, alone or the nearer of two, and up to the plane there, the foot
/// stays on the arch as by the distance.
#[test]
fn a_kept_side_reaches_a_target_on_the_arch() {
    for up_to in [json!({"body": "Near"}), json!([{"body": "Far"}, {"body": "Near"}]), json!({"origin": [30, 0, 0], "normal": [1, 0, 0]})] {
        let mut s = fin_on_an_arch();
        upright(&mut s, "Near", [[30, -50], [30, 50]], -20, 80);
        upright(&mut s, "Far", [[45, -50], [45, 50]], -20, 80);
        let mut p = by_30(json!([{"body": "Base"}]));
        p.as_object_mut().unwrap().remove("distance");
        p["up_to"] = up_to.clone();
        run(&mut s, "surface.extend", p);
        let want = over(40.0) + over(30.0);
        assert!((area(&mut s, "Fin") - want).abs() < 1e-3, "{up_to}: {}, not {want}", area(&mut s, "Fin"));
    }
}

/// The arch ends at x = 50. Extended by 60 the foot goes on along its circle, to
/// z = √(R² − 60²) − R, and the reply names the arch it runs past.
#[test]
fn a_side_past_the_end_of_its_arch_goes_on_along_it_and_is_said() {
    let mut s = fin_on_an_arch();
    let mut p = by_30(json!(true));
    p["distance"] = json!(60);
    let r = run(&mut s, "surface.extend", p);
    let said = r["warning"].as_str().unwrap_or_default();
    assert!(said.contains("a side of `Fin` runs on past the end of `Base`"), "{r}");
    let want = over(40.0) + over(60.0);
    assert!((area(&mut s, "Fin") - want).abs() < 1e-3, "{}, not {want}", area(&mut s, "Fin"));
}

/// A quarter pipe of radius 50, 40 tall, cut along the plane z = 10 − x / 5: at angle φ from the
/// extended end its foot is at 10 + 10 sin φ, and past it, 0.6 round, at 10 − 10 sin φ in that plane.
/// The piece kept is 50 (15 π − 10), the extension 50 ∫(30 + 10 sin φ) = 900 + 500 (1 − cos 0.6).
#[test]
fn a_side_cut_by_a_plane_stays_in_it() {
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "P"}));
    let half = 50.0 * std::f64::consts::FRAC_1_SQRT_2;
    run(&mut s, "sketch.arc.three_point", json!({"start": [-50, 0], "through": [-half, half], "end": [0, 50]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.extrude", json!({"sketch": "P", "curves": ["a1"], "distance": 40, "body_name": "Pipe"}));
    run(&mut s, "surface.trim", json!({"body": "Pipe", "plane": {"origin": [0, 0, 10], "normal": [0.2, 0, 1]}, "keep": [-half, half, 38]}));
    run(&mut s, "surface.extend", json!({"body": "Pipe", "edges": [[0, 50, 25]], "distance": 30, "keep_sides": []}));
    let want = 50.0 * (15.0 * std::f64::consts::PI - 10.0) + 900.0 + 500.0 * (1.0 - cad_geom::det::cos(0.6));
    assert!((area(&mut s, "Pipe") - want).abs() < 1e-3, "{}, not {want}", area(&mut s, "Pipe"));
}

/// A wall 20 × 10 keeps its foot on the floor it stands on: by 30 it is 50 × 10. The floor lowered by
/// 1 with a parameter, no side is on it: the extension fails and names it, and comes back with the
/// floor.
#[test]
fn a_sheet_moved_away_from_the_side_later_is_named() {
    let mut s = Session::default();
    run(&mut s, "parameters.change", json!({"name": "low", "expression": "0 mm"}));
    run(&mut s, "construct.plane.offset", json!({"base": "XY", "offset": "-low", "name": "Level"}));
    run(&mut s, "sketch.create", json!({"plane": "Level", "name": "F"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [-10, -10], "p1": [60, 10]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "F", "body_name": "Base"}));
    upright(&mut s, "Fin", [[0, 0], [20, 0]], 0, 10);
    run(&mut s, "surface.extend", json!({"body": "Fin", "edges": [[20, 0, 5]], "distance": 30, "keep_sides": true}));
    let id = s.doc.features.last().unwrap().id;
    assert!((area(&mut s, "Fin") - 500.0).abs() < 1e-6, "{}", area(&mut s, "Fin"));
    run(&mut s, "parameters.change", json!({"name": "low", "expression": "1 mm"}));
    let e = s.model.result(id).unwrap().error.clone().map(|e| format!("{e:?}")).unwrap_or_default();
    assert!(e.contains("no side beside the extended edges of `Fin` lies on `Base`"), "{e}");
    run(&mut s, "parameters.change", json!({"name": "low", "expression": "0 mm"}));
    assert!((area(&mut s, "Fin") - 500.0).abs() < 1e-6, "{}", area(&mut s, "Fin"));
}

/// A pipe of radius 50 along y, its top at z = 0 and its seam at x = 50, with a hole of radius 8 down
/// through its top 20 to one side, and a sheet standing on it that is extended by 30 across the hole.
/// The curve the foot follows closes on itself: past the hole it goes on along it, back onto the pipe
/// at 28, and ends there. Each half of the sheet is 600 + ∫(50 − √(50² − x²)); it leaves the pipe at
/// 12, where that is √(50² − 12²) − 50 = −1.461 high. Both ways round.
#[test]
fn a_foot_crosses_a_hole_in_the_pipe_it_stands_on() {
    for side in [1, -1] {
        let mut s = Session::default();
        run(&mut s, "sketch.create", json!({"plane": "XZ", "offset": -50, "name": "P"}));
        run(&mut s, "sketch.circle.center", json!({"center": [0, 50], "radius": 50}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.extrude", json!({"sketch": "P", "distance": 100, "body_name": "Pipe"}));
        upright(&mut s, "Fin", [[-30 * side, 0], [0, 0]], -20, 40);
        run(&mut s, "surface.trim", json!({"body": "Fin", "tool": {"body": "Pipe"}, "keep": [-15 * side, 0, 10]}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "offset": -15, "name": "H"}));
        run(&mut s, "sketch.circle.center", json!({"center": [20 * side, 0], "radius": 8}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.extrude", json!({"sketch": "H", "distance": 25, "body_name": "Hole"}));
        run(&mut s, "surface.trim", json!({"body": "Pipe", "tool": {"body": "Hole"}, "keep": [0, 0, -100]}));
        let r = run(&mut s, "surface.extend", json!({"body": "Fin", "edges": [[0, 0, 10]], "distance": 30, "keep_sides": [{"body": "Pipe"}]}));
        let said = r["warning"].as_str().unwrap_or_default();
        let from = format!("runs on past the end of `Pipe` at [{}, 0, -1.461]", 12 * side);
        assert!(said.contains(&from) && said.contains("That was a gap"), "{side}: {r}");
        let half = 600.0 + 1500.0 - 0.5 * (1200.0 + 2500.0 * cad_geom::det::asin(0.6));
        assert!((area(&mut s, "Fin") - 2.0 * half).abs() < 1e-3, "{side}: {}, not {}", area(&mut s, "Fin"), 2.0 * half);
    }
}

/// `Base`, over the line `points` of the plane y = 0 (x, and z downward), y −50 … 50, and `Fin`, 20
/// tall on y = 0 over x −30 … 0.
fn fin_on(points: Value) -> Session {
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane": "XZ", "offset": -50, "name": "B"}));
    run(&mut s, "sketch.line", json!({"points": points, "ids": ["a", "b"]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.extrude", json!({"sketch": "B", "curves": ["a", "b"], "distance": 100, "body_name": "Base"}));
    upright(&mut s, "Fin", [[-30, 0], [0, 0]], 0, 20);
    s
}

/// A plate whose edge at x = 10 turns straight down: the sheet goes on in the plate's plane, 60 × 20,
/// and one warning says that the plate turned away there. Where a wall stands on that edge instead, the
/// extension is refused, and says where.
#[test]
fn a_plate_that_turns_down_is_left_and_one_that_turns_up_refuses() {
    let extend = json!({"body": "Fin", "edges": [[0, 0, 10]], "distance": 30, "keep_sides": true});
    let mut s = fin_on(json!([[-40, 0], [10, 0], [10, 20]]));
    let r = run(&mut s, "surface.extend", extend.clone());
    let said = r["warning"].as_str().unwrap_or_default();
    assert!(said.contains("leaves `Base` at [10, 0, 0], where that turns away") && !said.contains("no longer meets"), "{r}");
    assert!((area(&mut s, "Fin") - 1200.0).abs() < 1e-6, "{}", area(&mut s, "Fin"));
    let mut s = fin_on(json!([[-40, 0], [10, 0], [10, -20]]));
    let e = s.execute("surface.extend", &extend).unwrap_err().to_string();
    assert!(e.contains("turns toward the extended surface"), "{e}");
}

/// The fin extended on a plane, an arch and a spline, the base cut along the fin's plane and the two
/// stitched: the fin has four edges, its foot one of them and shared; the base has three more and
/// what of its cut edge is not under the foot, two pieces: nine. On the arch without the option the
/// new foot is not on the base: its half of the fin's lower side stays open, one edge more.
#[test]
fn an_extended_sheet_with_its_side_kept_stitches_to_its_base() {
    let line = ("sketch.line", json!({"points": [[-50, 5], [50, -5]], "ids": ["b"]}), "b");
    let arc = ("sketch.arc.three_point", json!({"start": [-50, 8], "through": [0, 0], "end": [50, 8]}), "a1");
    let spline = ("sketch.spline.fit_point", json!({"points": [[-50, 8], [-20, 1], [0, 0], [25, 3], [50, 8]]}), "s1");
    for ((command, curve, id), keep, edges) in [(line, true, 9), (arc.clone(), true, 9), (spline, true, 9), (arc, false, 10)] {
        let mut s = Session::default();
        run(&mut s, "sketch.create", json!({"plane": "XZ", "offset": -50, "name": "B"}));
        run(&mut s, command, curve);
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.extrude", json!({"sketch": "B", "curves": [id], "distance": 100, "body_name": "Base"}));
        upright(&mut s, "Fin", [[-40, 0], [0, 0]], -15, 55);
        run(&mut s, "surface.trim", json!({"body": "Fin", "tool": {"body": "Base"}, "keep": [-20, 0, 20]}));
        run(&mut s, "surface.extend", by_30(json!(keep)));
        run(&mut s, "surface.trim", json!({"body": "Base", "plane": {"origin": [0, 0, 0], "normal": [0, 1, 0]}, "keep": [0, -25, 0]}));
        run(&mut s, "surface.stitch", json!({"bodies": ["Base", "Fin"], "allow_open": true}));
        let m = run(&mut s, "inspect.measure", json!({"bodies": ["Base"]}));
        let kernel = &m["bodies"][0]["kernel"];
        assert_eq!(
            (kernel["shells"].as_u64(), kernel["faces"].as_u64(), kernel["edges"].as_u64()),
            (Some(1), Some(2), Some(edges)),
            "{command} {keep}"
        );
    }
}

/// The fin on two bases that part at x = 0, one level and one falling by 3 in 4, each going on for 60:
/// which one to follow has to be said, whatever their order, and one alone is taken. A sheet in the fin's own plane that
/// its foot stands on edge to edge is no base, and the message says why.
#[test]
fn a_side_on_two_sheets_or_on_none_it_crosses_is_named() {
    let mut s = Session::default();
    upright(&mut s, "Fin", [[-30, 0], [0, 0]], 0, 20);
    for (name, end) in [("Level", [60, 0]), ("Falling", [48, 36])] {
        run(&mut s, "sketch.create", json!({"plane": "XZ", "offset": -50, "name": name}));
        run(&mut s, "sketch.line", json!({"points": [[-60, 0], [0, 0], end], "ids": ["a", "b"]}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.extrude", json!({"sketch": name, "curves": ["a", "b"], "distance": 100, "body_name": format!("{name} base")}));
    }
    let extend = |keep: Value| json!({"body": "Fin", "edges": [[0, 0, 10]], "distance": 30, "keep_sides": keep});
    for both in [json!(true), json!([{"body": "Level base"}, {"body": "Falling base"}]), json!([{"body": "Falling base"}, {"body": "Level base"}])] {
        let e = s.execute("surface.extend", &extend(both.clone())).unwrap_err().to_string();
        assert!(e.contains("`Level base`") && e.contains("`Falling base`") && e.contains("different ways"), "{both}: {e}");
    }
    run(&mut s, "surface.extend", extend(json!([{"body": "Falling base"}])));
    // 1200, and 30 × 22.5 / 2 below it
    assert!((area(&mut s, "Fin") - 1537.5).abs() < 1e-6, "{}", area(&mut s, "Fin"));

    let mut s = Session::default();
    upright(&mut s, "Fin", [[-30, 0], [0, 0]], 0, 20);
    upright(&mut s, "Below", [[-60, 0], [60, 0]], -20, 20);
    let e = s.execute("surface.extend", &extend(json!(true))).unwrap_err().to_string();
    assert!(e.contains("found only `Below`") && e.contains("run on into one another"), "{e}");
}

/// What has no such sides, or can't keep them yet, is refused before anything is saved.
#[test]
fn what_keeps_no_sides_is_refused_with_the_reason() {
    let mut s = fin_on_an_arch();
    let before = s.doc.features.len();
    for (more, why) in [
        (json!({"mode": "law", "angle": "10 deg"}), "Angle"),
        (json!({"up_to": "bounds"}), "`bounds`"),
        (json!({"up_to": {"body": "Base"}, "extend_target": true}), "`extend_target`"),
        (json!({"keep_sides": "Base"}), "`keep_sides`"),
        (json!({"keep_sides": [{"body": "None"}]}), "no body `None`"),
        (json!({"keep_sides": [{"body": "Fin"}]}), "the surface itself"),
    ] {
        let mut p = by_30(json!(true));
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let e = s.execute("surface.extend", &p).unwrap_err().to_string();
        assert!(e.contains(why), "{p}: {e}");
        assert_eq!(s.doc.features.len(), before);
    }
}

/// `extend-fin-off-its-arch-0.72.0.sc`, saved by SolidCraft 0.72.0: the fin extended by 30 without the
/// option. It opens as it was saved, its new foot flat: 30 × 40 more.
#[test]
fn an_extension_off_its_arch_saved_by_0_72_0_opens_the_same() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/extend-fin-off-its-arch-0.72.0.sc");
    let mut s = Session::default();
    run(&mut s, "doc.open", json!({"path": path}));
    assert!((area(&mut s, "Fin") - over(40.0) - 1200.0).abs() < 1e-3, "{}", area(&mut s, "Fin"));
    s.settle_recheck(true);
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
    assert!((area(&mut s, "Fin") - over(40.0) - 1200.0).abs() < 1e-3, "{}", area(&mut s, "Fin"));
}

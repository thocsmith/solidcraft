//! Mutual Trim with Extend leaves no narrow gap beside a sheet of several surfaces, and says where it
//! leaves one in a notch and where a side it extends comes away from a sheet it lay on (#37038, #37041).

use super::*;

/// The flat surface `name` with these corners, its axes `x` and `y` at `origin`.
fn flat(s: &mut Session, name: &str, [origin, x, y]: [[i32; 3]; 3], corners: &[[i32; 2]]) {
    run(s, "sketch.create", json!({"name": format!("S{name}"), "plane": {"origin": origin, "x_dir": x, "y_dir": y}}));
    run(s, "sketch.line", json!({"points": corners, "closed": true}));
    run(s, "sketch.finish", json!({}));
    run(s, "surface.patch", json!({"sketch": format!("S{name}"), "body_name": name}));
}

fn box_of([u0, v0]: [i32; 2], [u1, v1]: [i32; 2]) -> [[i32; 2]; 4] {
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

const LEVEL: [[i32; 3]; 3] = [[0, 0, 0], [1, 0, 0], [0, 1, 0]];
/// The plane y = 0, x across and z up; and x = `x`, y across and z up.
const FRONT: [[i32; 3]; 3] = [[0, 0, 0], [1, 0, 0], [0, 0, 1]];
fn across(x: i32) -> [[i32; 3]; 3] {
    [[x, 0, 0], [0, 1, 0], [0, 0, 1]]
}

fn whole_area(s: &mut Session) -> f64 {
    run(s, "inspect.measure", json!({}))["total"]["area_mm2"].as_f64().unwrap()
}

/// `F`, a floor 40 × 30 sewn to `A`, upright on its side y = 0 over x 0…25 and 20 high, and `B`,
/// upright on x = 32, 20 high, from y = `from` to 30 and from z = `low`.
fn joined(s: &mut Session, from: i32, low: i32) {
    flat(s, "F", LEVEL, &box_of([0, 0], [40, 30]));
    flat(s, "A", FRONT, &box_of([0, 0], [25, 20]));
    run(s, "surface.stitch", json!({"bodies": ["F", "A"], "allow_open": true}));
    flat(s, "B", across(32), &box_of([from, low], [30, 20]));
}

/// `A` stops 7 short of `B`, and `B` 5 short of `A`, or 4 short of the floor as well, or it reaches
/// `A`'s plane as drawn. 0.72.0 took `F` for cut, as its floor is, and left `A` at x = 25: 2200, 2200
/// and 2300 mm², without a word. They close: the floor whole, 1200, `A` 32 × 20 and `B` 30 × 20, 2440.
/// The same whichever is picked first, sewn or not, and when the design is opened again.
#[test]
fn a_joined_sheet_is_extended_beside_the_surface_that_is_cut() {
    let f = json!([[5, 15, 0], [38, 15, 0], [5, 0, 10]]);
    let b = json!([32, 25, 15]);
    for (from, low) in [(5, 4), (5, 0), (0, 0)] {
        for (first, stitch) in [("F", false), ("B", false), ("F", true), ("B", true)] {
            let what = format!("from y = {from}, z = {low}, {first} first, stitch {stitch}");
            let mut s = Session::default();
            joined(&mut s, from, low);
            let (keep, other, keep_with) = if first == "F" { (&f, "B", &b) } else { (&b, "F", &f) };
            let made = run(
                &mut s,
                "surface.trim",
                json!({"body": first, "with": other, "keep": keep, "keep_with": keep_with, "extend": true, "stitch": stitch}),
            );
            assert!(made["warning"].is_null(), "{what}: {made}");
            let mut cold = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
            for s in [&mut s, &mut cold] {
                assert!(rel(whole_area(s), 2440.0) < 1e-9, "{what}: {}", whole_area(s));
                assert_eq!(s.world_state().unwrap().bodies.len(), if stitch { 1 } else { 2 }, "{what}");
            }
        }
    }
}

/// #37038: a base 50 × 50 from (−10, −10) trimmed and sewn first with a sheet on y = 0, then with one
/// on x = 0, each from 3 to 40, z 3…20. The second trim left both sheets 3 short of each other, 3080
/// mm². The corner closes: 40 × 40 + 2 · 40 × 20 = 3200.
#[test]
fn a_corner_trimmed_and_sewn_one_sheet_at_a_time_closes() {
    let mut s = Session::default();
    flat(&mut s, "Base", LEVEL, &box_of([-10, -10], [40, 40]));
    flat(&mut s, "SheetA", FRONT, &box_of([3, 3], [40, 20]));
    flat(&mut s, "SheetB", across(0), &box_of([3, 3], [40, 20]));
    let trim = |with: &str, keep: Value, keep_with: [i32; 3]| json!({"body": "Base", "with": with, "keep": keep, "keep_with": keep_with, "extend": true, "stitch": true});
    run(&mut s, "surface.trim", trim("SheetA", json!([20, 20, 0]), [20, 0, 12]));
    let made = run(&mut s, "surface.trim", trim("SheetB", json!([[20, 20, 0], [20, 0, 12]]), [0, 20, 12]));
    assert!(made["warning"].is_null(), "{made}");
    assert!(rel(whole_area(&mut s), 3200.0) < 1e-9, "{}", whole_area(&mut s));
}

/// `Floor` 60 × 30 sewn to `Lip`, upright on y = 0, x 0…25, 20 high; `B` on x = `at`, y 5…30, and with
/// `list` also `C` on y = 20 from x = 0 to `B`, all 20 high. Trimmed with one another.
fn beside_a_lip(at: i32, list: bool) -> (f64, Value) {
    let mut s = Session::default();
    flat(&mut s, "Floor", LEVEL, &box_of([0, 0], [60, 30]));
    flat(&mut s, "Lip", FRONT, &box_of([0, 0], [25, 20]));
    run(&mut s, "surface.stitch", json!({"bodies": ["Floor", "Lip"], "allow_open": true}));
    flat(&mut s, "B", across(at), &box_of([5, 0], [30, 20]));
    let keep = json!([[5, 10, 0], [at + 5, 15, 0], [5, 25, 0], [5, 0, 10]]);
    let on_b = json!([[at, 10, 10], [at, 25, 10]]);
    let (with, keep_with) = if list {
        flat(&mut s, "C", [[0, 20, 0], [1, 0, 0], [0, 0, 1]], &box_of([0, 0], [at, 20]));
        (json!(["B", "C"]), json!([on_b, [[10, 20, 10]]]))
    } else {
        (json!("B"), on_b)
    };
    let trim = json!({"body": "Floor", "with": with, "keep": keep, "keep_with": keep_with, "extend": true, "stitch": false});
    let made = run(&mut s, "surface.trim", trim);
    (whole_area(&mut s), made["warning"].clone())
}

/// `Lip` ends 20 short of `B` on x = 45, as far as it is high: that is as drawn, in a trim of two (60 × 30 +
/// 25 × 20 + 25 × 20 = 2800) and in one of three, where `C` (45 × 20) also takes the floor's corner
/// 15 × 10 beyond both: 2800 + 900 − 150 = 3550, as on 0.72.0. With `B` on x = 32 the gap is 7, less
/// than 0.414 of 20, and both close it: `Lip` gains 7 × 20 and `B` 5 × 20. Of two that is 2800 + 240; of
/// three, less the corner 28 × 10 and with `C` 32 × 20, 2800 + 240 − 280 + 640 = 3400.
#[test]
fn a_joined_sheet_is_extended_over_a_narrow_gap_only_in_a_pair_and_in_a_list() {
    for (at, list, want) in [(45, false, 2800.0), (45, true, 3550.0), (32, false, 3040.0), (32, true, 3400.0)] {
        let (area, warning) = beside_a_lip(at, list);
        assert!(rel(area, want) < 1e-9, "x = {at}, list {list}: {area}, not {want}");
        assert!(warning.is_null(), "x = {at}, list {list}: {warning}");
    }
}

/// `F`, 40 × 30, sewn to a quarter of a cylinder of radius 20 about y = −20, z = 0, over x 0…25, whose side
/// stops 7 short of `B` on x = 32, y −20…30, z 0…20. It goes on to `B`, 32 · 10π, and `B` loses the
/// quarter disc under it: 1200 + 320π + 1000 − 100π. 0.72.0 left 1200 + 250π + 1000, without a word.
#[test]
fn a_joined_curved_sheet_is_extended_beside_the_surface_that_is_cut() {
    let half = 20.0 * std::f64::consts::FRAC_1_SQRT_2;
    let mut s = Session::default();
    flat(&mut s, "F", LEVEL, &box_of([0, 0], [40, 30]));
    run(&mut s, "sketch.create", json!({"name": "SA", "plane": {"origin": [0, 0, 0], "x_dir": [0, 1, 0], "y_dir": [0, 0, 1]}}));
    let made = run(&mut s, "sketch.arc.three_point", json!({"start": [0, 0], "through": [half - 20.0, half], "end": [-20, 20]}));
    run(&mut s, "sketch.finish", json!({}));
    let curve = made["created"]["curves"][0].clone();
    run(&mut s, "surface.extrude", json!({"sketch": "SA", "curves": [curve], "distance": 25, "body_name": "A"}));
    run(&mut s, "surface.stitch", json!({"bodies": ["F", "A"], "allow_open": true}));
    flat(&mut s, "B", across(32), &box_of([-20, 0], [30, 20]));
    let keep = json!([[5, 15, 0], [38, 15, 0], [10, half - 20.0, half]]);
    let made =
        run(&mut s, "surface.trim", json!({"body": "F", "with": "B", "keep": keep, "keep_with": [32, 15, 10], "extend": true, "stitch": false}));
    assert!(made["warning"].is_null(), "{made}");
    let want = 2200.0 + 220.0 * std::f64::consts::PI;
    assert!(rel(whole_area(&mut s), want) < 1e-6, "{}, not {want}", whole_area(&mut s));
}

/// [`joined`] with `B` drawn 50 lower, in a component moved up by 50: closed as if drawn there, 2440.
#[test]
fn a_joined_sheet_is_extended_to_one_in_a_moved_component() {
    for first in ["F", "B"] {
        let mut s = Session::default();
        flat(&mut s, "F", LEVEL, &box_of([0, 0], [40, 30]));
        flat(&mut s, "A", FRONT, &box_of([0, 0], [25, 20]));
        run(&mut s, "surface.stitch", json!({"bodies": ["F", "A"], "allow_open": true}));
        run(&mut s, "component.create", json!({"name": "Part", "grounded": false}));
        flat(&mut s, "B", [[32, 0, -50], [0, 1, 0], [0, 0, 1]], &box_of([5, 0], [30, 20]));
        run(&mut s, "occurrence.move", json!({"occurrence": "Part:1", "translate": [0, 0, 50]}));
        run(&mut s, "component.activate", json!({"component": "root"}));
        let (f, b) = (json!([[5, 15, 0], [38, 15, 0], [5, 0, 10]]), json!([32, 25, 15]));
        let (keep, other, keep_with) = if first == "F" { (&f, "B", &b) } else { (&b, "F", &f) };
        let trim = json!({"body": first, "with": other, "keep": keep, "keep_with": keep_with, "extend": true, "stitch": false});
        let made = run(&mut s, "surface.trim", trim);
        assert!(made["warning"].is_null(), "{first} first: {made}");
        assert!(rel(whole_area(&mut s), 2440.0) < 1e-9, "{first} first: {}", whole_area(&mut s));
    }
}

/// `Plate` on x = 30, y 0…60 and z 7…24, with a notch from y = 25 to `to` up from its lower side to
/// z = `top`, and `Wall` on y = 30, x 0…`end`, z 7…18, trimmed with each other. The area, and the warning.
fn into_a_notch(end: i32, to: i32, top: i32, first: &str) -> (f64, String) {
    let mut s = Session::default();
    flat(&mut s, "Plate", across(30), &[[0, 7], [25, 7], [25, top], [to, top], [to, 7], [60, 7], [60, 24], [0, 24]]);
    flat(&mut s, "Wall", [[0, 30, 0], [1, 0, 0], [0, 0, 1]], &box_of([0, 7], [end, 18]));
    let (wall, plates) = (json!([5, 30, 12]), json!([[30, 5, 12], [30, 55, 12]]));
    let (keep, other, keep_with) = if first == "Wall" { (&wall, "Plate", &plates) } else { (&plates, "Wall", &wall) };
    let made =
        run(&mut s, "surface.trim", json!({"body": first, "with": other, "keep": keep, "keep_with": keep_with, "extend": true, "stitch": false}));
    (whole_area(&mut s), made["warning"].as_str().unwrap_or_default().to_string())
}

/// `Wall` stops 5 short of `Plate`, whose notch is as high as it, and is extended into it: it ends there on
/// nothing. The notch may be meant, so it stays, 60 × 17 − 10 × 11 = 910 beside `Wall`'s 30 × 11, as on
/// 0.72.0; but each side of it is told, with how far it is from `Wall`: 5 and 5, or 5 and 7 with the notch to
/// y = 37 (60 × 17 − 12 × 11 = 888). Nothing is told where `Wall` is drawn to x = 30, nor of a passage, a
/// notch to z = 14 only (60 × 17 − 10 × 7), over which `Wall` ends on `Plate`.
#[test]
fn both_sides_of_a_notch_a_sheet_is_extended_into_are_told_and_stay() {
    for first in ["Wall", "Plate"] {
        for (to, plate, gap) in [(35, 910.0, "5 mm"), (37, 888.0, "7 mm")] {
            let (area, said) = into_a_notch(25, to, 18, first);
            assert!(rel(area, plate + 330.0) < 1e-9, "{first} first, to {to}: {area}");
            assert_eq!(said.matches("the gap between them is left open").count(), 2, "{first} first, to {to}: {said}");
            assert!(said.contains("(30.000, 25.000, ") && said.contains(&format!("(30.000, {to}.000, ")), "{first} first: {said}");
            assert!(said.contains("5 mm short of") && said.contains(gap), "{first} first, to {to}: {said}");
        }
        for (end, top, plate) in [(30, 18, 910.0), (25, 14, 950.0)] {
            let (area, said) = into_a_notch(end, 35, top, first);
            assert!(rel(area, plate + 330.0) < 1e-9, "{first} first, {end}, {top}: {area}");
            assert_eq!(said, "", "{first} first, {end}, {top}");
        }
    }
}

/// `Base`, an arch of radius (50² + 8²) / 16 = 160.25 whose top is the line x = 0, z = 0, `Fin`, upright on
/// y = 0 over x −40…0 and trimmed to it, and `Post`, upright on x = 30 from y = 5. Extended to `Post`,
/// `Fin`'s foot runs on level: its corner (30, 0, 0) is √(160.25² + 30²) − 160.25 = 2.784 from the base,
/// and the trim says so. With a base that is flat past x = 0 it says nothing: the foot stays on it.
#[test]
fn a_foot_that_leaves_a_curved_base_in_a_mutual_trim_is_told() {
    for curved in [true, false] {
        let mut s = Session::default();
        run(&mut s, "sketch.create", json!({"name": "B", "plane": {"origin": [0, 50, 0], "x_dir": [1, 0, 0], "y_dir": [0, 0, 1]}}));
        let made = if curved {
            run(&mut s, "sketch.arc.three_point", json!({"start": [-50, -8], "through": [0, 0], "end": [50, -8]}))
        } else {
            run(&mut s, "sketch.line", json!({"points": [[-50, 0], [50, 0]]}))
        };
        run(&mut s, "sketch.finish", json!({}));
        let curve = made["created"]["curves"][0].clone();
        run(&mut s, "surface.extrude", json!({"sketch": "B", "curves": [curve], "distance": 100, "body_name": "Base"}));
        flat(&mut s, "Fin", FRONT, &box_of([-40, -15], [0, 40]));
        run(&mut s, "surface.trim", json!({"body": "Fin", "tool": {"body": "Base"}, "keep": [-20, 0, 20]}));
        flat(&mut s, "Post", across(30), &box_of([5, -15], [40, 40]));
        let trim = json!({"body": "Fin", "with": "Post", "keep": [-20, 0, 20], "keep_with": [30, 20, 20], "extend": true, "stitch": false});
        let made = run(&mut s, "surface.trim", trim);
        let said = made["warning"].as_str().unwrap_or_default();
        if curved {
            assert!(said.contains("`Fin` no longer meets `Base`") && said.contains("2.784 mm"), "{said}");
        } else {
            assert!(!said.contains("no longer meets"), "{said}");
        }
    }
}

/// `mutual-trim-joined-sheet-0.72.0.sc`, saved by SolidCraft 0.72.0 (`solidcraft-cli run --save`): [`joined`]
/// with `B` standing on the floor from y = 5, trimmed with `F` first. 0.72.0 left `A` at x = 25 and `B`
/// at y = 5: 1200 + 25 × 20 + 25 × 20 = 2200.
///
/// This build (the split family's pending result version, `split-mutual-trim-joined-sheets.txt`) closes the
/// two: 2440. Opened, the design is shown as saved; the rebuild says it came out differently, and Undo
/// shows the trim as it is now.
#[test]
fn a_mutual_trim_of_a_joined_sheet_saved_by_0_72_0_is_closed_when_opened() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/mutual-trim-joined-sheet-0.72.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    assert!(rel(whole_area(&mut s), 2200.0) < 1e-9, "shown as saved: {}", whole_area(&mut s));
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently"), "{said}");
    run(&mut s, "edit.undo", json!({}));
    assert!(rel(whole_area(&mut s), 2440.0) < 1e-9, "the rebuild: {}", whole_area(&mut s));
}

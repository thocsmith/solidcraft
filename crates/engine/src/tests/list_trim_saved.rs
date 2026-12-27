use super::*;

/// The design of `mutual-trim-list-leaning-corner-0.70.0.sc`: a base (x, y -10…40), `Leaning` on
/// the plane y = z tan 15° (x 3…40, z 3…20) and `Upright` on x = 0 (y 3…40, z 3…20), trimmed by
/// one another as one list, extended to meet and stitched into the base.
fn leaning_corner(s: &mut Session) {
    let (sin, cos) = (15f64.to_radians().det_sin(), 15f64.to_radians().det_cos());
    for (name, origin, x, y, size) in [
        ("Base", [-10.0, -10.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [50.0, 50.0]),
        ("Leaning", [3.0, 3.0 * sin / cos, 3.0], [1.0, 0.0, 0.0], [0.0, sin, cos], [37.0, 17.0 / cos]),
        ("Upright", [0.0, 3.0, 3.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [37.0, 17.0]),
    ] {
        let sketch = format!("{name} sketch");
        run(s, "sketch.create", json!({"plane": {"origin": origin, "x_dir": x, "y_dir": y}, "name": sketch}));
        run(s, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": size}));
        run(s, "sketch.finish", json!({}));
        run(s, "surface.patch", json!({"sketch": sketch, "body_name": name}));
    }
    let keep_with = json!([[20, 11.0 * sin / cos, 11], [0, 20, 11]]);
    let trim = json!({"body": "Base", "with": ["Leaning", "Upright"], "keep": [20, 20, 0], "keep_with": keep_with, "extend": true, "stitch": true});
    run(s, "surface.trim", trim);
}

/// The fixture `name`, opened, with what its rebuild says once it is done.
fn opened(name: &str) -> (Session, String) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures").join(name);
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let said = s.settle_recheck(true).join(" ");
    (s, said)
}

/// The area of each body, by name.
fn areas(s: &mut Session) -> Vec<(String, f64)> {
    let m = run(s, "inspect.measure", json!({}));
    let mut all: Vec<(String, f64)> =
        m["bodies"].as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap().to_string(), b["area_mm2"].as_f64().unwrap())).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// The bodies of `s` are those of `want`, by name, with those areas.
fn is(s: &mut Session, want: &[(&str, f64)], what: &str) {
    let got = areas(s);
    let same = got.len() == want.len() && got.iter().zip(want).all(|((name, area), (n, a))| name == n && rel(*area, *a) < 1e-6);
    assert!(same, "{what}: {got:?} against {want:?}");
}

/// Whether the trim `name` is saved as decided for all its surfaces together; none: nothing is saved of it.
fn together(s: &Session, name: &str) -> Option<bool> {
    let saved = serde_json::to_value(&s.doc.find_feature(name).unwrap().kind).unwrap();
    saved.to_string().contains("decided_together").then(|| saved.to_string().contains("\"decided_together\":true"))
}

/// SolidCraft 0.70.0 saved the fixture from the design above. The three close a corner: the base
/// is 40 × 40, `Leaning` 40 wide and 20 / cos 15° long, and `Upright` runs from y = z tan 15° to
/// 40 over its 20: 1600 + 800 / cos 15° + 800 - 200 tan 15° = 3174.6311058418. `Upright`'s end,
/// at y = 3, is past `Leaning` above z = 3 / tan 15° = 11.196 and short of it below. 0.70.0 took
/// the two to meet as they are and left the triangle between them open, 3 wide and 11.196 high:
/// 4.5 / tan 15° = 16.7942 less. A new list continues that side too (#37040); the saved one keeps
/// what it was built to, also rebuilt.
#[test]
fn a_list_trim_saved_by_0_70_0_with_a_corner_left_open_stays_as_it_was() {
    let (sin, cos) = (15f64.to_radians().det_sin(), 15f64.to_radians().det_cos());
    let closed = 1600.0 + 800.0 / cos + 800.0 - 200.0 * sin / cos;
    let mut fresh = Session::default();
    leaning_corner(&mut fresh);
    is(&mut fresh, &[("Base", closed)], "built here");
    let (mut s, said) = opened("mutual-trim-list-leaning-corner-0.70.0.sc");
    assert!(!said.contains("came out differently"), "{said}");
    is(&mut s, &[("Base", closed - 4.5 * cos / sin)], "as 0.70.0 built it");
}

/// The surfaces of `mutual-trim-list-of-three-0.75.0.sc`, upright and `H` = 10 high: `A` on y = 0 from
/// x = -50 to 0, where it ends on `B`, on x = 0 from y = -10 to 50, and `C` on x + y = 40 from (-8, 48)
/// to (48, -8).
fn three(s: &mut Session) {
    run(s, "parameters.add", json!({"name": "H", "expression": "10 mm"}));
    for (name, p, q) in [("A", [-50, 0], [0, 0]), ("B", [0, -10], [0, 50]), ("C", [-8, 48], [48, -8])] {
        let sketch = format!("{name} sketch");
        run(s, "sketch.create", json!({"plane": "XY", "name": sketch}));
        run(s, "sketch.line", json!({"points": [p, q], "ids": ["w1"]}));
        run(s, "sketch.finish", json!({}));
        run(s, "surface.extrude", json!({"sketch": sketch, "curves": ["w1"], "distance": "H", "body_name": name}));
    }
}

/// Those three trimmed by one another with Extend, `C` kept at `c`.
fn trim_of_three(c: [f64; 3]) -> Value {
    json!({"body": "A", "keep": [-5, 0, 4], "with": ["C", "B"], "keep_with": [c, [0, 20, 4]], "extend": true, "stitch": false})
}

/// SolidCraft 0.75.0 saved the fixture from [`three`], trimmed as one list. `A` keeps its 50 and `B`
/// the 40 from `A` to `C`. 0.75.0 cut `C` by `B` and by `A` carried on past `B`: 40 √2. A new list
/// leaves `A` where it ends, so `C` runs on to (48, -8): 48 √2. The saved one goes on following edits
/// as it was built: `H` from 10 to 20 doubles all three (`C` 1131.371), Undo gives the first back, and
/// with another place to keep picked on the same part of `C` it is still the release's.
#[test]
fn a_list_trim_saved_by_0_75_0_follows_edits_as_it_was_built() {
    let (short, long) = (40.0 * 2f64.sqrt(), 48.0 * 2f64.sqrt());
    let high = |c: f64, h: f64| [("A", 50.0 * h), ("B", 40.0 * h), ("C", c * h)];
    let mut fresh = Session::default();
    three(&mut fresh);
    let name = run(&mut fresh, "surface.trim", trim_of_three([20.0, 20.0, 4.0]))["name"].as_str().unwrap().to_string();
    is(&mut fresh, &high(long, 10.0), "built here");
    assert_eq!(together(&fresh, &name), Some(true));

    let (mut s, said) = opened("mutual-trim-list-of-three-0.75.0.sc");
    assert!(!said.contains("came out differently"), "{said}");
    is(&mut s, &high(short, 10.0), "opened");
    run(&mut s, "parameters.change", json!({"name": "H", "expression": "20 mm"}));
    is(&mut s, &high(short, 20.0), "twice as high");
    run(&mut s, "edit.undo", json!({}));
    is(&mut s, &high(short, 10.0), "undone");
    let id = s.doc.find_feature("Trim1").unwrap().id;
    run(&mut s, "timeline.redefine", json!({"feature": id, "command": "surface.trim", "params": trim_of_three([25.0, 15.0, 4.0])}));
    is(&mut s, &high(short, 10.0), "picked again");
    run(&mut s, "parameters.change", json!({"name": "H", "expression": "20 mm"}));
    is(&mut s, &high(short, 20.0), "picked again and twice as high");
    assert_eq!(together(&s, "Trim1"), None, "saved as it was");
}

/// A trim of two saves nothing of how a list is decided, and one that an edit makes a list is a new one.
#[test]
fn a_trim_of_two_made_a_list_by_an_edit_is_decided_together() {
    let mut s = Session::default();
    three(&mut s);
    let two = json!({"body": "A", "keep": [-5, 0, 4], "with": "B", "keep_with": [0, 20, 4], "extend": true, "stitch": false});
    let id = run(&mut s, "surface.trim", two)["feature"].as_u64().unwrap();
    let name = s.doc.feature(id).unwrap().name.clone();
    assert_eq!(together(&s, &name), None);
    run(&mut s, "timeline.redefine", json!({"feature": id, "command": "surface.trim", "params": trim_of_three([20.0, 20.0, 4.0])}));
    assert_eq!(together(&s, &name), Some(true));
    is(&mut s, &[("A", 500.0), ("B", 400.0), ("C", 480.0 * 2f64.sqrt())], "a list now");
}

/// SolidCraft 0.75.0 saved `mutual-trim-list-stitched-roof-0.75.0.sc`: a floor 60 × 60 on z = 0, `P`
/// upright on x = 12, y -20…20 and 15 high, and `Q` from x = 20, as wide and as high, leaning 8° toward
/// `P`, listed floor, `Q`, `P`, with Extend and Stitch. It extended the two until they met, h = 8 / tan 8°
/// over the floor, and sewed the three: 42 × 60 + 40 h + 40 h / cos 8° = 7096.213. A new list leaves
/// `Q` apart; the saved one still builds, also rebuilt.
#[test]
fn a_stitched_list_trim_saved_by_0_75_0_still_builds() {
    let (sin, cos) = (8f64.to_radians().det_sin(), 8f64.to_radians().det_cos());
    let h = 8.0 * cos / sin;
    let roof = 2520.0 + 40.0 * h + 40.0 * h / cos;
    let (mut s, said) = opened("mutual-trim-list-stitched-roof-0.75.0.sc");
    assert!(!said.contains("came out differently") && !said.contains("no longer builds"), "{said}");
    is(&mut s, &[("Floor", roof)], "opened");
    let id = s.doc.find_feature("Trim1").unwrap().id;
    let keep_with = json!([[20.0 - 6.0 * sin / cos, 1, 6], [12, 1, 6]]);
    let again = json!({"body": "Floor", "keep": [1, 1, 0], "with": ["Q", "P"], "keep_with": keep_with, "extend": true, "stitch": true});
    run(&mut s, "timeline.redefine", json!({"feature": id, "command": "surface.trim", "params": again}));
    is(&mut s, &[("Floor", roof)], "rebuilt with other places picked");
}

/// `s` as a design saved before a list was decided for all its surfaces together: without the field.
fn saved_before(s: &Session) -> Session {
    fn without(v: &mut Value) {
        match v {
            Value::Object(of) => {
                of.remove("decided_together");
                of.values_mut().for_each(without);
            }
            Value::Array(of) => of.iter_mut().for_each(without),
            _ => {}
        }
    }
    let mut design: Value = serde_json::from_str(&s.doc.to_json()).unwrap();
    without(&mut design);
    Session::new(solidcraft_doc::Document::from_json(&design.to_string()).unwrap())
}

/// A list saved before is trimmed two by two as such lists are since #41914: a part that the next surface
/// passes by is kept, and one that stops short is extended before its first cut. Three upright sheets 10
/// high round the triangle (0, 0), (40, 0), (0, 40): `A` on y = 0, `B` on x = 0 and `C` from (-8, 48) to
/// (48, -8). `B` keeps the 40 between the others and `C` its 40 √2; `A` keeps an outer part 10 long, in
/// every order of the list:
///
/// - the one before `B`, of x -10…50, with and without Extend;
/// - the same of x -10…30, which stops 10 short of `C`;
/// - the one past `C`, of x 3…50, with `B` over y 3…50, both 3 short of the corner between them.
///
/// An edit of what to keep leaves the list saved, and trimmed, as it was.
#[test]
fn a_list_trim_saved_before_keeps_a_part_the_next_surface_passes_by() {
    let slant = 400.0 * 2f64.sqrt();
    for (a, on_a, from_b, extend) in
        [([-10, 50], -5.0, -10, false), ([-10, 50], -5.0, -10, true), ([-10, 30], -5.0, -10, true), ([3, 50], 45.0, 3, true)]
    {
        for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let what = format!("A {a:?} kept at {on_a}, Extend {extend}, {order:?}");
            let trim = |on_c: [f64; 3]| {
                let at = [("A", [on_a, 0.0, 4.0]), ("B", [0.0, 20.0, 4.0]), ("C", on_c)];
                let [(body, keep), with @ ..] = order.map(|k| at[k]);
                json!({"body": body, "keep": keep, "with": with.map(|w| w.0), "keep_with": with.map(|w| w.1), "extend": extend, "stitch": false})
            };
            let mut s = Session::default();
            for (name, p, q) in [("A", [a[0], 0], [a[1], 0]), ("B", [0, from_b], [0, 50]), ("C", [-8, 48], [48, -8])] {
                let sketch = format!("{name} sketch");
                run(&mut s, "sketch.create", json!({"plane": "XY", "name": sketch}));
                run(&mut s, "sketch.line", json!({"points": [p, q], "ids": ["w1"]}));
                run(&mut s, "sketch.finish", json!({}));
                run(&mut s, "surface.extrude", json!({"sketch": sketch, "curves": ["w1"], "distance": 10, "body_name": name}));
            }
            let made = run(&mut s, "surface.trim", trim([20.0, 20.0, 4.0]));
            let (id, name) = (made["feature"].as_u64().unwrap(), made["name"].as_str().unwrap());
            let want = [("A", 100.0), ("B", 400.0), ("C", slant)];
            is(&mut s, &want, &format!("{what}: a new list"));
            assert_eq!(together(&s, name), Some(true), "{what}");
            let mut s = saved_before(&s);
            assert_eq!(together(&s, name), None, "{what}");
            is(&mut s, &want, &format!("{what}: saved before"));
            run(&mut s, "timeline.redefine", json!({"feature": id, "command": "surface.trim", "params": trim([25.0, 15.0, 4.0])}));
            is(&mut s, &want, &format!("{what}: picked again"));
            assert_eq!(together(&s, name), None, "{what}: saved as it was");
        }
    }
}

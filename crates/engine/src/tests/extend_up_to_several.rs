//! Surface Extend up to several bodies and faces, each edge to the first it meets (#37159).

use super::*;

const NAMES: [&str; 4] = ["W1", "W2", "W3", "W4"];

/// The sheet `Fl`, 40 × 30 at z = 10 over x 20 … 60, y 10 … 40, and four walls 40 tall round it, each
/// a body: `W1` and `W2` on x = 0 and x = 100 over y 0 … 60, `W3` and `W4` on y = 0 and y = 60 over
/// x 0 … 100.
fn boxed() -> Session {
    let mut s = Session::default();
    let up = |across: [i64; 3], origin: [i64; 3]| json!({"origin": origin, "x_dir": across, "y_dir": [0, 0, 1]});
    let walls = [
        ("W1", up([0, 1, 0], [0, 0, 0]), 60),
        ("W2", up([0, 1, 0], [100, 0, 0]), 60),
        ("W3", up([1, 0, 0], [0, 0, 0]), 100),
        ("W4", up([1, 0, 0], [0, 60, 0]), 100),
    ];
    for (name, plane, long) in walls {
        patch(&mut s, name, plane, [[0, 0], [long, 0], [long, 40], [0, 40]]);
    }
    patch(&mut s, "Fl", json!({"origin": [0, 0, 10], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}), [[20, 10], [60, 10], [60, 40], [20, 40]]);
    s
}

fn patch(s: &mut Session, name: &str, plane: Value, corners: [[i64; 2]; 4]) {
    let sketch = format!("{name} sketch");
    run(s, "sketch.create", json!({"plane": plane, "name": sketch}));
    run(s, "sketch.line", json!({"points": corners, "closed": true}));
    run(s, "sketch.finish", json!({}));
    run(s, "surface.patch", json!({"sketch": sketch, "body_name": name}));
}

/// `Fl` extended at its four sides up to `up_to`.
fn all_round(up_to: Value) -> Value {
    json!({"body": "Fl", "edges": [[20, 25, 10], [60, 25, 10], [40, 10, 10], [40, 40, 10]], "up_to": up_to})
}

fn area(s: &mut Session, name: &str) -> f64 {
    run(s, "inspect.measure", json!({"bodies": [name]}))["bodies"][0]["area_mm2"].as_f64().unwrap()
}

/// Up to the four walls, 20 and 40 away in x and 10 and 20 in y, one command makes the sheet the
/// whole floor, 100 × 60 = 6000; the walls, given as bodies or as their faces, in any order or one
/// twice, stay as they are. The same after saving.
#[test]
fn a_sheet_goes_up_to_the_wall_each_side_faces() {
    let bodies = json!([{"body": "W1"}, {"body": "W2"}, {"body": "W3"}, {"body": "W4"}]);
    let faces = json!([{"body": "W4", "point": [50, 60, 20]}, {"body": "W1"}, {"body": "W3", "point": [50, 0, 20]}, {"body": "W2"}, {"body": "W1"}]);
    for up_to in [bodies, faces] {
        let mut s = boxed();
        let r = run(&mut s, "surface.extend", all_round(up_to.clone()));
        assert!(r["warning"].is_null(), "{r}");
        assert!((area(&mut s, "Fl") - 6000.0).abs() < 1e-6, "{up_to}: {}", area(&mut s, "Fl"));
        for (name, whole) in NAMES.iter().zip([2400.0, 2400.0, 4000.0, 4000.0]) {
            assert!((area(&mut s, name) - whole).abs() < 1e-6, "{up_to}: {name}");
        }
        let mut cold = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
        assert!((area(&mut cold, "Fl") - 6000.0).abs() < 1e-6, "{up_to}");
    }
}

/// Of two sheets across the way, at x = 80 and x = 100, one edge stops at the nearer whatever the
/// order they are given in: 60 × 30 = 1800.
#[test]
fn an_edge_stops_at_the_first_it_meets() {
    for names in [["Near", "W2"], ["W2", "Near"]] {
        let mut s = boxed();
        patch(&mut s, "Near", json!({"origin": [80, 0, 0], "x_dir": [0, 1, 0], "y_dir": [0, 0, 1]}), [[0, 0], [60, 0], [60, 40], [0, 40]]);
        run(&mut s, "surface.extend", json!({"body": "Fl", "edges": [[60, 25, 10]], "up_to": [{"body": names[0]}, {"body": names[1]}]}));
        assert!((area(&mut s, "Fl") - 1800.0).abs() < 1e-6, "{names:?}: {}", area(&mut s, "Fl"));
    }
}

/// A nearer sheet that covers only part of the edge (its side y −20 … 25, or a strip y 20 … 30 in
/// its middle) does not stop all of it: running on through it to the one behind would leave a slit.
/// Refused, naming it, in either order, and nothing is added. Alone it stops the edge, its surface
/// extended: 60 × 30 = 1800.
#[test]
fn a_sheet_that_covers_part_of_the_edge_is_not_run_through() {
    for (from, to) in [(-20, 25), (20, 30)] {
        let mut s = boxed();
        let plane = json!({"origin": [80, 0, 0], "x_dir": [0, 1, 0], "y_dir": [0, 0, 1]});
        patch(&mut s, "Near", plane, [[from, 0], [to, 0], [to, 40], [from, 40]]);
        let up_to = |targets: Value| json!({"body": "Fl", "edges": [[60, 25, 10]], "up_to": targets});
        let before = s.doc.features.len();
        for names in [["Near", "W2"], ["W2", "Near"]] {
            let targets = json!([{"body": names[0]}, {"body": names[1]}]);
            let e = s.execute("surface.extend", &up_to(targets)).unwrap_err().to_string();
            assert!(e.contains("`Near` covers only part of the extended edge"), "{from} {names:?}: {e}");
            assert_eq!(s.doc.features.len(), before);
        }
        run(&mut s, "surface.extend", up_to(json!({"body": "Near"})));
        assert!((area(&mut s, "Fl") - 1800.0).abs() < 1e-6, "{from}: {}", area(&mut s, "Fl"));
    }
}

/// A list of one is that one alone, saved as it always was.
#[test]
fn a_list_of_one_is_saved_as_that_one() {
    let kind = |up_to: Value| {
        let mut s = boxed();
        run(&mut s, "surface.extend", json!({"body": "Fl", "edges": [[60, 25, 10]], "up_to": up_to}));
        serde_json::to_value(&s.doc.features.last().unwrap().kind).unwrap()
    };
    assert_eq!(kind(json!([{"body": "W2"}])), kind(json!({"body": "W2"})));
    assert_eq!(kind(json!([{"body": "W2"}, {"body": "W2"}])), kind(json!({"body": "W2"})));
    let face = json!({"body": "W2", "point": [100, 30, 20]});
    assert_eq!(kind(json!([face])), kind(face));
}

/// Refused, nothing added: a plane or a word in a list, a body that isn't there, the sheet itself,
/// more than 64, a tangent extension and one that grows its target.
#[test]
fn a_list_takes_bodies_and_faces_only() {
    let mut s = boxed();
    let before = s.doc.features.len();
    let many: Vec<Value> = (0..65).map(|_| json!({"body": "W1"})).collect();
    for (up_to, more, why) in [
        (json!([{"body": "W1"}, "XY"]), json!({}), "take"),
        (json!([{"body": "W1"}, {"origin": [0, 0, 0], "normal": [1, 0, 0]}]), json!({}), "take"),
        (json!([{"body": "W1"}, {"body": "Nobody"}]), json!({}), "no body `Nobody`"),
        (json!([{"body": "W1"}, {"body": "Fl"}]), json!({}), "itself"),
        (json!([{"body": "W1"}, {"body": "Fl", "point": [40, 25, 10]}]), json!({}), "the surface itself"),
        (json!(many), json!({}), "at most 64"),
        (json!([{"body": "W1"}, {"body": "W2"}]), json!({"mode": "tangent"}), "mode natural"),
        (json!([{"body": "W1"}, {"body": "W2"}]), json!({"extend_target": true}), "whole body"),
    ] {
        let mut p = all_round(up_to);
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let e = s.execute("surface.extend", &p).unwrap_err().to_string();
        assert!(e.contains(why), "{p}: {e}");
        assert_eq!(s.doc.features.len(), before);
    }
}

/// `extend-up-to-one-body-0.72.0.sc`, saved by SolidCraft 0.72.0: the same sheet up to the four walls
/// stitched into one body. It opens as it was saved, with nothing to say: 6000.
#[test]
fn an_extension_up_to_one_body_saved_by_0_72_0_opens_the_same() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/extend-up-to-one-body-0.72.0.sc");
    let mut s = Session::default();
    run(&mut s, "doc.open", json!({"path": path}));
    assert!((area(&mut s, "Fl") - 6000.0).abs() < 1e-6, "{}", area(&mut s, "Fl"));
    s.settle_recheck(true);
    // (The stitched walls say that they stay open.)
    assert!(s.model.results.iter().all(|r| r.error.is_none()));
    assert!(s.model.results.last().is_some_and(|r| r.warning.is_none()));
    assert!((area(&mut s, "Fl") - 6000.0).abs() < 1e-6, "{}", area(&mut s, "Fl"));
}

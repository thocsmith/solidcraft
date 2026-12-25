//! Surface Extend up to a face of the sheet it extends, along the edge of the face beside (#38615).

use super::*;

/// The issue's sheet: a floor 100 × 60, the wall `A` on its side x = 100 (`tall`, all along) and
/// the wall `B` on its side y = 0 over x 0 … 60, 40 tall, stitched into `Floor`.
fn stitched(tall: f64) -> Session {
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "F"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 60]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "F", "body_name": "Floor"}));
    for (name, points, height) in [("A", [[100, 0], [100, 60]], tall), ("B", [[0, 0], [60, 0]], 40.0)] {
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": format!("S{name}")}));
        run(&mut s, "sketch.line", json!({"points": points, "ids": ["w"]}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.extrude", json!({"sketch": format!("S{name}"), "curves": ["w"], "distance": height, "body_name": name}));
    }
    run(&mut s, "surface.stitch", json!({"bodies": ["Floor", "A", "B"], "allow_open": true}));
    s
}

fn extend(s: &mut Session) -> Value {
    run(s, "surface.extend", json!({"body": "Floor", "edges": [[60, 0, 20]], "up_to": {"body": "Floor", "point": [100, 30, 20]}}))
}

/// The area and the kernel's face and edge counts of the one body.
fn shown(s: &mut Session) -> (f64, u64, u64) {
    let m = run(s, "inspect.measure", json!({"bodies": ["Floor"]}));
    let b = &m["bodies"][0];
    (b["area_mm2"].as_f64().unwrap(), b["kernel"]["faces"].as_u64().unwrap(), b["kernel"]["edges"].as_u64().unwrap())
}

/// `B` grows to `A` and is joined to it and to the floor: 6000 + 2400 + 4000 = 12400, three faces of
/// four edges, three of them shared, so 9; nothing to say. The same after saving. With `A` 60
/// tall `B`'s whole end is joined to part of `A`'s: 13600, that side split at 40, so 10 edges.
#[test]
fn a_wall_extends_to_the_other_wall_of_its_sheet() {
    let mut s = stitched(40.0);
    let r = extend(&mut s);
    assert!(r["warning"].is_null(), "{r}");
    let (area, faces, edges) = shown(&mut s);
    assert!((area - 12400.0).abs() < 1e-6 && (faces, edges) == (3, 9), "{area} {faces} {edges}");
    let mut cold = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
    assert_eq!(shown(&mut cold).1, 3);
    assert!((shown(&mut cold).0 - 12400.0).abs() < 1e-6);
    let mut s = stitched(60.0);
    extend(&mut s);
    let (area, faces, edges) = shown(&mut s);
    assert!((area - 13600.0).abs() < 1e-6 && (faces, edges) == (3, 10), "{area} {faces} {edges}");
}

/// Up to a wall 30 tall the last 10 of the end run past it: built, 6000 + 1800 + 4000 = 11800, and
/// said, with the middle of the open stretch, (100, 0, 35).
#[test]
fn an_end_past_the_other_wall_s_edge_is_said() {
    let mut s = stitched(30.0);
    let said = extend(&mut s)["warning"].as_str().unwrap_or_default().to_string();
    assert!(said.contains("10 mm of the extended edge runs past the edge") && said.contains("[100, 0, 35]"), "{said}");
    let (area, faces, edges) = shown(&mut s);
    assert!((area - 11800.0).abs() < 1e-6 && (faces, edges) == (3, 10), "{area} {faces} {edges}");
}

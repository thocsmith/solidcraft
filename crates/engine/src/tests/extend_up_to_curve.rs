use super::*;

/// The 20 x 20 sheet `Sheet` on XY from the origin, and the parameter `L`, 27 mm.
fn sheet(s: &mut Session) {
    run(s, "parameters.add", json!({"name": "L", "expression": "27 mm"}));
    run(s, "sketch.create", json!({"plane": "XY", "name": "S"}));
    run(s, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [20, 20]}));
    run(s, "sketch.finish", json!({}));
    run(s, "surface.patch", json!({"sketch": "S", "body_name": "Sheet"}));
}

/// A 3D sketch `Curve` with the line `L` out along x, `z` up, past both sides of the sheet.
fn line_at_l(s: &mut Session, z: f64) {
    run(s, "sketch.create3d", json!({"name": "Curve"}));
    run(s, "sketch.line3d", json!({"points": [["L", -5, z], ["L", 25, z]]}));
    run(s, "sketch.finish", json!({}));
}

fn area(s: &Session, name: &str) -> f64 {
    solidcraft_kernel::measure(&s.world_state().unwrap().body(name).unwrap().body).unwrap().area
}

fn is(s: &Session, want: f64, what: &str) {
    let got = area(s, "Sheet");
    assert!((got - want).abs() < 1e-6, "{what}: {got}, not {want}");
}

fn extend(more: Value) -> Value {
    let mut p = json!({"body": "Sheet", "edges": [[20, 10, 0]], "up_to": {"sketch": "Curve"}});
    for (k, v) in more.as_object().unwrap() {
        p[k.as_str()] = v.clone();
    }
    p
}

/// The new edge follows the curve: x = L, 27 (540), then 35 (700), then 24 (480), through Undo and Redo, and
/// saved and opened. Moved back across the sheet, to x = 15, the extension fails and says why, and it comes
/// back with the curve.
#[test]
fn an_extension_up_to_a_curve_follows_it() {
    for mode in ["natural", "tangent", "curvature"] {
        let mut s = Session::default();
        sheet(&mut s);
        line_at_l(&mut s, 0.0);
        let made = run(&mut s, "surface.extend", extend(json!({"mode": mode})));
        let id = made["feature"].as_u64().unwrap();
        assert!(made["warning"].is_null(), "{mode}: {made}");
        is(&s, 540.0, mode);
        for (l, want) in [("35 mm", 700.0), ("24 mm", 480.0)] {
            run(&mut s, "parameters.change", json!({"name": "L", "expression": l}));
            is(&s, want, l);
        }
        run(&mut s, "edit.undo", json!({}));
        is(&s, 700.0, "undone");
        run(&mut s, "edit.redo", json!({}));
        is(&s, 480.0, "redone");
        let mut opened = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
        is(&opened, 480.0, "opened");
        run(&mut opened, "parameters.change", json!({"name": "L", "expression": "30 mm"}));
        is(&opened, 600.0, "opened and changed");
        // A change that breaks a feature is kept or refused as any other is; either way the sheet is not cut.
        if s.execute("parameters.change", &json!({"name": "L", "expression": "15 mm"})).is_ok() {
            assert!(s.model.result(id).unwrap().error.is_some(), "{mode}: {}", area(&s, "Sheet"));
            run(&mut s, "parameters.change", json!({"name": "L", "expression": "27 mm"}));
            is(&s, 540.0, "back past the edge");
        }
    }
}

/// A curve 3 mm above the sheet's plane: the sheet stays flat, 540, and the feature warns of the 3 mm.
#[test]
fn a_curve_off_the_extension_is_said_with_its_gap() {
    let mut s = Session::default();
    sheet(&mut s);
    line_at_l(&mut s, 3.0);
    let made = run(&mut s, "surface.extend", extend(json!({})));
    let said = made["warning"].as_str().unwrap_or_default();
    assert!(said.contains("does not lie on the extended surface") && said.contains("up to 3 mm"), "{made}");
    is(&s, 540.0, "flat");
}

/// Planar curves of a sketch: the line named, or both pieces of a corner line with none named (the edge goes to
/// x = 25 at y = 0, to 30 at y = 10, and back to 25 at y = 20: 20 · 27.5 = 550); construction geometry is
/// left out. A curve the sketch does not have, a law extension and an unknown key are refused.
#[test]
fn planar_curves_of_a_sketch_are_picked_by_id() {
    let mut s = Session::default();
    sheet(&mut s);
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Curve"}));
    run(&mut s, "sketch.line", json!({"points": [[25, 0], [30, 10], [25, 20]], "ids": ["low", "high"]}));
    run(&mut s, "sketch.finish", json!({}));
    let before = s.doc.features.len();
    for (more, says) in [
        (json!({"up_to": {"sketch": "Curve", "curves": ["none"]}}), "curve `none`"),
        (json!({"up_to": {"sketch": "Curve", "curves": "low"}}), "must list curve ids"),
        (json!({"up_to": {"sketch": "Curve", "point": [1, 2, 3]}}), "not `point`"),
        (json!({"mode": "law"}), "not supported yet"),
    ] {
        let e = s.execute("surface.extend", &extend(more.clone())).unwrap_err().to_string();
        assert!(e.contains(says), "{more}: {e}");
    }
    assert_eq!(s.doc.features.len(), before);
    run(&mut s, "surface.extend", extend(json!({})));
    is(&s, 550.0, "both pieces");
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "surface.extend", extend(json!({"up_to": {"sketch": "Curve", "curves": ["high", "low"]}})));
    is(&s, 550.0, "named, the other way round");
}

/// The curve is read where it is shown. The sketch lies in the part `Tool`, moved 5 mm along x after the sheet
/// was extended up to it: 540, then 640, and the same opened.
#[test]
fn an_extension_follows_a_curve_in_a_moved_part() {
    let mut s = Session::default();
    sheet(&mut s);
    run(&mut s, "component.create", json!({"name": "Tool", "grounded": false}));
    line_at_l(&mut s, 0.0);
    run(&mut s, "component.activate", json!({"component": "root"}));
    let curve = s.doc.features.iter().find(|f| f.name == "Curve").unwrap().id;
    run(&mut s, "surface.extend", extend(json!({"up_to": {"sketch": curve}})));
    is(&s, 540.0, "as made");
    run(&mut s, "occurrence.move", json!({"occurrence": "Tool:1", "space": "world", "translate": [5, 0, 0]}));
    is(&s, 640.0, "the part moved");
    let opened = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
    is(&opened, 640.0, "opened");
}

/// `extend-up-to-curve-0.72.0.sc` was saved by SolidCraft 0.72.0: the sheet's edge x = 20 extended up to the
/// plane x = 27, 540, and a sketch `Curve` with a line on x = 31, before Extend took a curve. Opened and
/// rebuilt it is that 540 still, and its edge, now at x = 27, extends up to the line: 31 · 20 = 620.
#[test]
fn a_design_saved_by_0_72_0_extends_up_to_a_curve() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/extend-up-to-curve-0.72.0.sc");
    let mut s = Session::default();
    run(&mut s, "doc.open", json!({"path": path}));
    is(&s, 540.0, "opened");
    let said = s.settle_recheck(true);
    assert!(said.is_empty(), "nothing came out differently: {said:?}");
    is(&s, 540.0, "rebuilt");
    run(&mut s, "surface.extend", extend(json!({"edges": [[27, 10, 0]]})));
    is(&s, 620.0, "up to the line");
}

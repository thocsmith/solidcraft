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

/// SolidCraft 0.70.0 saved the fixture from the design above. The three close a corner: the base
/// is 40 × 40, `Leaning` 40 wide and 20 / cos 15° long, and `Upright` runs from y = z tan 15° to
/// 40 over its 20: 1600 + 800 / cos 15° + 800 - 200 tan 15° = 3174.6311058418. `Upright`'s end,
/// at y = 3, is past `Leaning` above z = 3 / tan 15° = 11.196 and short of it below. 0.70.0 took
/// the two to meet as they are and left the triangle between them open, 3 wide and 11.196 high:
/// 4.5 / tan 15° = 16.7942 less. Now that side is continued too (#37040). Opened, the design is
/// shown as saved, the rebuild says the base came out differently, and Undo shows it rebuilt as
/// built fresh here.
#[test]
fn a_list_trim_saved_by_0_70_0_with_a_corner_left_open_says_it_came_out_differently() {
    let (sin, cos) = (15f64.to_radians().det_sin(), 15f64.to_radians().det_cos());
    let closed = 1600.0 + 800.0 / cos + 800.0 - 200.0 * sin / cos;
    let saved = closed - 4.5 * cos / sin;
    let near = |s: &mut Session, want: f64, what: &str| {
        let m = run(s, "inspect.measure", json!({}));
        let got = m["bodies"][0]["area_mm2"].as_f64().unwrap();
        assert!(m["bodies"].as_array().unwrap().len() == 1 && rel(got, want) < 1e-7, "{what}: {got} against {want}");
    };
    let mut fresh = Session::default();
    leaning_corner(&mut fresh);
    near(&mut fresh, closed, "built here");

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/mutual-trim-list-leaning-corner-0.70.0.sc");
    let mut opened = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut opened, "doc.open", json!({"path": path}));
    near(&mut opened, saved, "shown as 0.70.0 saved it at first");
    let said = opened.settle_recheck(true).join(" ");
    assert!(said.contains("Base came out differently"), "{said}");
    near(&mut opened, saved, "kept as saved");
    run(&mut opened, "edit.undo", json!({}));
    near(&mut opened, closed, "rebuilt as built here");
}

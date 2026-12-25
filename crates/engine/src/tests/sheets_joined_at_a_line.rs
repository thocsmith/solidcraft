use super::*;

/// The walls' tips, from (x, 0): 40 long each.
const TIPS: [(f64, f64); 3] = [(40.0, 0.0), (0.0, 40.0), (-24.0, -32.0)];

/// Three walls 40 long and 20 high on the line at (`x`, 0), stitched into the body `name`.
fn star(s: &mut Session, name: &str, x: f64) {
    let sketch = format!("Arms{name}");
    run(s, "sketch.create", json!({"plane": "XY", "name": sketch}));
    for (a, b) in TIPS {
        run(s, "sketch.line", json!({"points": [[x, 0], [x + a, b]]}));
    }
    run(s, "sketch.finish", json!({}));
    let names = [name.to_owned(), format!("{name}2"), format!("{name}3")];
    for (curve, wall) in ["l1", "l2", "l3"].iter().zip(&names) {
        run(s, "surface.extrude", json!({"sketch": sketch, "curves": [curve], "distance": 20, "body_name": wall}));
    }
    run(s, "surface.stitch", json!({"bodies": names}));
}

/// The design of `sheets-joined-at-a-line-0.72.0.sc`: four such bodies, each rebuilt by one later
/// feature: stitched again alone, turned over, the first wall made 5 longer, and trimmed to the
/// part above z = 5.
fn stars_rebuilt(s: &mut Session) {
    star(s, "Sewn", 0.0);
    run(s, "surface.stitch", json!({"bodies": ["Sewn"]}));
    star(s, "Turned", 200.0);
    run(s, "surface.reverse_normal", json!({"body": "Turned"}));
    star(s, "Longer", 400.0);
    run(s, "surface.extend", json!({"body": "Longer", "edges": [[440, 0, 10]], "distance": 5}));
    star(s, "Cut", 600.0);
    let plane = json!({"origin": [0, 0, 5], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]});
    run(s, "surface.trim", json!({"body": "Cut", "plane": plane, "keep": [620, 0, 10]}));
}

/// The area of each body of [`stars_rebuilt`], three walls of 40 · 20 = 800: turned or stitched
/// again 2400, one 5 longer 2400 + 5 · 20, and 15 high 3 · 40 · 15.
const AREAS: [(&str, f64); 4] = [("Sewn", 2400.0), ("Turned", 2400.0), ("Longer", 2500.0), ("Cut", 1800.0)];

/// Each body of [`stars_rebuilt`] in `shells` shells with the vertices `vertices` gives it, in
/// [`AREAS`]' order: three faces, 11 edges (three walls of 4, two of them sharing one).
fn check(s: &mut Session, shells: u64, vertices: [u64; 4], what: &str) {
    for ((name, area), vertices) in AREAS.into_iter().zip(vertices) {
        let m = run(s, "inspect.measure", json!({"bodies": [name]}));
        let b = &m["bodies"][0];
        let kernel = &b["kernel"];
        assert_eq!(
            (kernel["shells"].as_u64(), kernel["faces"].as_u64(), kernel["edges"].as_u64(), kernel["vertices"].as_u64()),
            (Some(shells), Some(3), Some(11), Some(vertices)),
            "{what}, {name}: {b}"
        );
        assert!(rel(b["area_mm2"].as_f64().unwrap(), area) < 1e-9, "{what}, {name}: {b}");
    }
}

/// SolidCraft 0.72.0 saved `sheets-joined-at-a-line-0.72.0.sc` from the design above. The three
/// walls came out of the first Stitch as one shell of 8 vertices (the line's two ends and two at
/// each tip), and each later feature let the third wall go, silently: two shells, the wall on
/// copies of the line's ends (10 vertices), or at the trim on a copy of the cut's (9). This build
/// keeps the walls one shell of 8 vertices. So opened, the bodies are shown as saved, the rebuild
/// says they came out differently and keeps them, and Undo shows them joined, as the design built
/// fresh here.
#[test]
fn sheets_let_go_at_their_line_by_0_72_0_say_they_came_out_differently() {
    let mut fresh = Session::default();
    stars_rebuilt(&mut fresh);
    check(&mut fresh, 1, [8; 4], "built here");

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/sheets-joined-at-a-line-0.72.0.sc");
    let saved = [10, 8, 10, 9];
    let mut opened = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut opened, "doc.open", json!({"path": path}));
    check(&mut opened, 2, saved, "shown as 0.72.0 saved it at first");
    let said = opened.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently") && said.contains("Undo"), "{said}");
    for (name, _) in AREAS {
        assert!(said.contains(name), "{name}: {said}");
    }
    check(&mut opened, 2, saved, "kept as saved");
    run(&mut opened, "edit.undo", json!({}));
    check(&mut opened, 1, [8; 4], "rebuilt");
}

/// One feature after another on one body of three walls on a line, none lets a wall go: turned
/// over, a wall made longer by 5, split at z = 10 (six faces; the line has one corner there, so
/// 8 + 3 + 1 vertices), stitched again alone, moved, and written to STEP and read back, always one
/// shell of 2500 mm².
#[test]
fn a_chain_of_features_keeps_sheets_joined_at_their_line() {
    let mut s = Session::default();
    star(&mut s, "Star", 0.0);
    let plane = json!({"origin": [0, 0, 10], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]});
    let steps = [
        ("surface.reverse_normal", json!({"body": "Star"}), (3, 8), 2400.0),
        ("surface.extend", json!({"body": "Star", "edges": [[40, 0, 10]], "distance": 5}), (3, 8), 2500.0),
        ("solid.split_face", json!({"faces": [[20, 0, 5], [0, 20, 5], [-12, -16, 5]], "plane": plane}), (6, 12), 2500.0),
        ("surface.stitch", json!({"bodies": ["Star"]}), (6, 12), 2500.0),
        ("solid.move", json!({"bodies": ["Star"], "translate": [5, 0, 0]}), (6, 12), 2500.0),
    ];
    let holds = |s: &mut Session, (faces, vertices): (u64, u64), area: f64, what: &str| {
        let m = run(s, "inspect.measure", json!({}));
        assert_eq!(m["body_count"], 1, "{what}: {m}");
        let kernel = &m["bodies"][0]["kernel"];
        assert_eq!(
            (kernel["shells"].as_u64(), kernel["faces"].as_u64(), kernel["vertices"].as_u64()),
            (Some(1), Some(faces), Some(vertices)),
            "{what}: {m}"
        );
        assert!(rel(m["bodies"][0]["area_mm2"].as_f64().unwrap(), area) < 1e-9, "{what}: {m}");
    };
    for (id, params, counts, area) in steps {
        run(&mut s, id, params);
        holds(&mut s, counts, area, id);
    }
    let dir = tempfile::tempdir().unwrap();
    let (step, design) = (dir.path().join("star.step"), dir.path().join("star.sc"));
    run(&mut s, "file.export", json!({"path": step}));
    run(&mut s, "file.save", json!({"path": design}));
    for (command, path) in [("file.import", step), ("doc.open", design)] {
        let mut back = Session::default();
        run(&mut back, command, json!({"path": path}));
        holds(&mut back, (6, 12), 2500.0, command);
    }
}

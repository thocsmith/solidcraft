use super::*;

/// Three walls from the line at (0, 0), 40 long each: where each starts and ends.
const STAR: [[(f64, f64); 2]; 3] = [[(0.0, 0.0), (40.0, 0.0)], [(0.0, 0.0), (0.0, 40.0)], [(0.0, 0.0), (-24.0, -32.0)]];

/// The three walls of [`STAR`] and a fourth, 30 long, from the first one's far end.
const STAR_AND_ONE: [[(f64, f64); 2]; 4] = [STAR[0], STAR[1], STAR[2], [(40.0, 0.0), (40.0, 30.0)]];

/// Three walls 40 long and 20 high on the line at (`x`, 0), stitched into the body `name`.
fn star(s: &mut Session, name: &str, x: f64) {
    walls(s, name, x, &STAR);
}

/// Walls 20 high on the lines `on`, each moved by `x`, stitched into the body `name`.
fn walls(s: &mut Session, name: &str, x: f64, on: &[[(f64, f64); 2]]) {
    let sketch = format!("Arms{name}");
    run(s, "sketch.create", json!({"plane": "XY", "name": sketch}));
    for [a, b] in on {
        run(s, "sketch.line", json!({"points": [[x + a.0, a.1], [x + b.0, b.1]]}));
    }
    run(s, "sketch.finish", json!({}));
    let names: Vec<String> = (1..=on.len()).map(|k| if k == 1 { name.to_owned() } else { format!("{name}{k}") }).collect();
    for (wall, k) in names.iter().zip(1..) {
        let curve = format!("l{k}");
        run(s, "surface.extrude", json!({"sketch": sketch, "curves": [curve], "distance": 20, "body_name": wall}));
    }
    run(s, "surface.stitch", json!({"bodies": names}));
}

/// The design of `sheets-joined-at-a-line-0.72.0.sc`: five such bodies, each rebuilt by a later
/// feature: stitched again alone, turned over, the first wall made 5 longer, trimmed to the part
/// above z = 5, and, with the fourth wall, turned over and rounded by 2 where that one starts.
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
    walls(s, "Round", 800.0, &STAR_AND_ONE);
    run(s, "surface.reverse_normal", json!({"body": "Round"}));
    run(s, "solid.fillet", json!({"edges": [[840, 0, 10]], "radius": 2}));
}

/// Each body of [`stars_rebuilt`] with its faces, edges and area. Three walls of 40 · 20 = 800 have
/// 11 edges (4 each, two of them sharing one): turned or stitched again 2400, one 5 longer 2400 +
/// 5 · 20, and 15 high 3 · 40 · 15. The fourth wall adds 3 edges and 600; the round adds a face
/// and 3 edges, takes 2 · 20 off each of its two walls and is a quarter of 2 pi 2 · 20.
const MADE: [(&str, u64, u64, f64); 5] = [
    ("Sewn", 3, 11, 2400.0),
    ("Turned", 3, 11, 2400.0),
    ("Longer", 3, 11, 2500.0),
    ("Cut", 3, 11, 1800.0),
    ("Round", 5, 17, 2920.0 + 20.0 * std::f64::consts::PI),
];

/// Each body of [`stars_rebuilt`] in `shells` shells with the vertices `vertices` gives it, in
/// [`MADE`]'s order, and the faces, edges and area it says.
fn check(s: &mut Session, shells: u64, vertices: [u64; 5], what: &str) {
    for ((name, faces, edges, area), vertices) in MADE.into_iter().zip(vertices) {
        let m = run(s, "inspect.measure", json!({"bodies": [name]}));
        let b = &m["bodies"][0];
        let kernel = &b["kernel"];
        assert_eq!(
            (kernel["shells"].as_u64(), kernel["faces"].as_u64(), kernel["edges"].as_u64(), kernel["vertices"].as_u64()),
            (Some(shells), Some(faces), Some(edges), Some(vertices)),
            "{what}, {name}: {b}"
        );
        assert!(rel(b["area_mm2"].as_f64().unwrap(), area) < 1e-9, "{what}, {name}: {b}");
    }
}

/// SolidCraft 0.72.0 saved `sheets-joined-at-a-line-0.72.0.sc` from the design above. The three
/// walls came out of the first Stitch as one shell of 8 vertices (the line's two ends and two at
/// each tip), and each later feature let the third wall go, silently: two shells, the wall on
/// copies of the line's ends (10 vertices), or at the trim on a copy of the cut's (9). With the
/// fourth wall, 10 vertices and 2 more at the round came out as 14. This build keeps the walls one
/// shell of 8 vertices, and of 12. So opened, the bodies are shown as saved, the rebuild
/// says they came out differently and keeps them, and Undo shows them joined, as the design built
/// fresh here.
#[test]
fn sheets_let_go_at_their_line_by_0_72_0_say_they_came_out_differently() {
    let mut fresh = Session::default();
    stars_rebuilt(&mut fresh);
    let joined = [8, 8, 8, 8, 12];
    check(&mut fresh, 1, joined, "built here");

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/sheets-joined-at-a-line-0.72.0.sc");
    let saved = [10, 8, 10, 9, 14];
    let mut opened = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut opened, "doc.open", json!({"path": path}));
    check(&mut opened, 2, saved, "shown as 0.72.0 saved it at first");
    let said = opened.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently") && said.contains("Undo"), "{said}");
    for (name, ..) in MADE {
        assert!(said.contains(name), "{name}: {said}");
    }
    check(&mut opened, 2, saved, "kept as saved");
    run(&mut opened, "edit.undo", json!({}));
    check(&mut opened, 1, joined, "rebuilt");
}

/// The design's one body: one shell, its faces and vertices, and its area.
fn holds(s: &mut Session, (faces, vertices): (u64, u64), area: f64, what: &str) {
    let m = run(s, "inspect.measure", json!({}));
    assert_eq!(m["body_count"], 1, "{what}: {m}");
    let kernel = &m["bodies"][0]["kernel"];
    assert_eq!(
        (kernel["shells"].as_u64(), kernel["faces"].as_u64(), kernel["vertices"].as_u64()),
        (Some(1), Some(faces), Some(vertices)),
        "{what}: {m}"
    );
    assert!(rel(m["bodies"][0]["area_mm2"].as_f64().unwrap(), area) < 1e-9, "{what}: {m}");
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
    for (id, params, counts, area) in steps {
        run(&mut s, id, params);
        holds(&mut s, counts, area, id);
    }
    let dir = tempfile::tempdir().unwrap();
    let (step, design) = (dir.path().join("star.step"), dir.path().join("star.sc"));
    run(&mut s, "file.export", json!({"path": step}));
    run(&mut s, "file.save", json!({"path": design}));
    for path in [step, design] {
        let mut back = Session::default();
        run(&mut back, "doc.open", json!({"path": path}));
        holds(&mut back, (6, 12), 2500.0, &path.to_string_lossy());
    }
}

/// Edit Face on a wall made longer, in a body whose other two walls bow and can't follow a corner
/// that moves: 0.72.0 took those apart at the Extend, and so edited it. The flat wall, 45 long and
/// 20 high, with one corner of its four raised by 5: a top corner adds 45 · 5 / 2 = 112.5 mm², a
/// bottom one takes as much away. At the free end every wall keeps its corners (8 vertices), at
/// the line the edited wall leaves that end of it (9), and the other end keeps the body one shell.
#[test]
fn a_wall_made_longer_is_edited_beside_walls_that_cannot_follow() {
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Arms"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], [40, 0]]}));
    run(&mut s, "sketch.spline.fit_point", json!({"points": [[0, 0], [-3, 20], [0, 40]]}));
    run(&mut s, "sketch.spline.fit_point", json!({"points": [[0, 0], [-9, -19], [-24, -32]]}));
    run(&mut s, "sketch.finish", json!({}));
    for (curve, wall) in [("l1", "Flat"), ("s1", "Bowed"), ("s2", "Bowed2")] {
        run(&mut s, "surface.extrude", json!({"sketch": "Arms", "curves": [curve], "distance": 20, "body_name": wall}));
    }
    run(&mut s, "surface.stitch", json!({"bodies": ["Bowed", "Bowed2"]}));
    run(&mut s, "surface.stitch", json!({"bodies": ["Bowed", "Flat"]}));
    run(&mut s, "surface.extend", json!({"body": "Bowed", "edges": [[40, 0, 10]], "distance": 5}));
    let before = run(&mut s, "inspect.measure", json!({}))["bodies"][0]["area_mm2"].as_f64().unwrap();
    holds(&mut s, (3, 8), before, "made longer");
    let mut came: Vec<(bool, u64)> = Vec::new();
    for at in [[0, 0], [0, 1], [1, 0], [1, 1]] {
        let moves = json!([{"at": at, "by": [0, 0, 5]}]);
        run(&mut s, "surface.edit_face", json!({"body": "Bowed", "face": [20, 0, 10], "freeform": true, "moves": moves}));
        let m = run(&mut s, "inspect.measure", json!({}));
        let b = &m["bodies"][0];
        let more = b["area_mm2"].as_f64().unwrap() - before;
        assert!((more.abs() - 112.5).abs() < 1e-6, "{at:?}: {b}");
        let vertices = b["kernel"]["vertices"].as_u64().unwrap();
        holds(&mut s, (3, vertices), before + more, &format!("{at:?}"));
        came.push((more > 0.0, vertices));
        run(&mut s, "edit.undo", json!({}));
    }
    came.sort_unstable();
    assert_eq!(came, [(false, 8), (false, 9), (true, 8), (true, 9)]);
}

/// Three walls on a line, the first made 5 longer, sewn to another sheet by a feature that needs to
/// know which surface each face came from; 0.72.0 could say so only of walls it had taken apart.
/// - Mutual Trim, stitched, with a sheet 16 by 16 at z = 12: the walls' parts above it, (45 + 40 +
///   40) · 8 = 1000, and the 8 by 8 of it between the first two; 8 vertices and three more at its
///   corners.
/// - Surface Fillet and Chamfer of 2, both trimmed, where a wall 10 long stands across the first
///   one at x = 25: 23 · 20 of the first wall and 3 · 20 of the other are left beside the other
///   two walls (1600), with a quarter round of 2 pi 2 · 20 or a chamfer 2 √2 · 20 between them; 8
///   vertices, two at the round and two at the other wall's far end.
#[test]
fn a_joined_body_is_trimmed_and_rounded_with_another_sheet() {
    let made = |s: &mut Session| {
        star(s, "Star", 0.0);
        run(s, "surface.extend", json!({"body": "Star", "edges": [[40, 0, 10]], "distance": 5}));
    };
    let mut s = Session::default();
    made(&mut s);
    run(&mut s, "sketch.create", json!({"plane": {"origin": [0, 0, 12], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "Square"}));
    run(&mut s, "sketch.line", json!({"points": [[-8, -8], [8, -8], [8, 8], [-8, 8]], "closed": true}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Square", "body_name": "Floor"}));
    let cut = json!({"body": "Star", "with": "Floor", "keep": [20, 0, 15], "keep_with": [7, 6, 12], "stitch": true});
    run(&mut s, "surface.trim", cut);
    holds(&mut s, (4, 11), 1064.0, "Mutual Trim");
    let between = [
        ("surface.fillet", json!({"radius": 2}), 20.0 * std::f64::consts::PI),
        ("surface.chamfer", json!({"distance": 2}), 40.0 * std::f64::consts::SQRT_2),
    ];
    for (id, size, area) in between {
        let mut s = Session::default();
        made(&mut s);
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Across"}));
        run(&mut s, "sketch.line", json!({"points": [[25, -5], [25, 5]]}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.extrude", json!({"sketch": "Across", "curves": ["l1"], "distance": 20, "body_name": "Wall"}));
        let mut params = json!({"a": {"body": "Star", "point": [20, 0, 10]}, "b": {"body": "Wall", "point": [25, 4, 10]}, "trim": "both"});
        params.as_object_mut().unwrap().extend(size.as_object().unwrap().clone());
        run(&mut s, id, params);
        holds(&mut s, (5, 12), 2120.0 + area, id);
    }
}

/// A wall untrimmed in place in a body of three on a line keeps the line's corners.
#[test]
fn a_wall_untrimmed_in_place_keeps_its_line() {
    let mut s = Session::default();
    star(&mut s, "Star", 0.0);
    run(&mut s, "surface.untrim", json!({"face": {"body": "Star", "point": [20, 0, 10]}, "outer": true, "in_place": true}));
    holds(&mut s, (3, 8), 2400.0, "untrimmed");
}

//! Surface Extend on sides that meet at a corner of one curved sheet, in one feature and in several
//! (#47172, #47173): the side beside an extended one goes on past the old corner, so the next
//! extension takes all of it, and a saved pick stays on the side that was picked though that side is
//! in one edge in one version and in two in another.

use serde_json::Value;
use solidcraft_derive::json;

use crate::Session;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    match s.execute(id, &p) {
        Ok(v) => v,
        Err(e) => panic!("{id} {p}: {e}"),
    }
}

/// The one sheet's area, and its box: its low corner, then its high one.
fn measured(s: &mut Session) -> (f64, [f64; 6]) {
    let m = run(s, "inspect.measure", json!({}));
    let b = m["bodies"][0].clone();
    let at = |i: usize| b["bbox"][if i < 3 { "min" } else { "max" }][i % 3].as_f64().unwrap_or(f64::NAN);
    (b["area_mm2"].as_f64().unwrap_or(f64::NAN), std::array::from_fn(at))
}

/// What feature `name` warns of, empty for nothing; it must not have failed.
fn said(s: &mut Session, name: &str) -> String {
    let r = run(s, "timeline.inspect", json!({"feature": name}));
    assert!(r["error"].is_null(), "{r}");
    r["warning"].as_str().unwrap_or_default().to_string()
}

fn off(got: f64, want: f64) -> f64 {
    (got / want - 1.0).abs()
}

/// Where a sheet stands: `size` times as large, turned by (cos, sin) about z, `far` from the origin.
#[derive(Clone, Copy)]
struct Placed {
    size: f64,
    turn: [f64; 2],
    far: [f64; 3],
}

const PLAIN: Placed = Placed { size: 1.0, turn: [1.0, 0.0], far: [0.0; 3] };

impl Placed {
    fn at(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let ([c, s], [a, b, e], k) = (self.turn, self.far, self.size);
        [a + k * (c * x - s * y), b + k * (s * x + c * y), e + k * z]
    }
}

const FAR: [f64; 3] = [30.0, 120.0, 10.0];
const RIGHT: [f64; 3] = [100.0, 60.0, 0.5];
const NEAR: [f64; 3] = [30.0, 0.0, 0.0];
const LEFT: [f64; 3] = [0.0, 60.0, 0.0];

/// The issue's sheet, 100 by 120: lofted through the sections at y = 0, 40, 80 and 120, each a spline
/// through points at x = 0, 30, 60 and 100.
fn lofted(at: Placed) -> Session {
    let mut s = Session::default();
    let heights = [[0.0; 4], [0.0, 8.0, -4.0, 2.4], [0.0, -6.0, 3.0, -1.8], [0.0, 10.0, -5.0, 3.0]];
    let [c, sn] = at.turn;
    let mut sections = Vec::new();
    for (i, z) in heights.iter().enumerate() {
        let name = format!("S{i}");
        let plane = json!({"origin": at.at([0.0, 40.0 * i as f64, 0.0]), "x_dir": [c, sn, 0], "y_dir": [0, 0, 1]});
        run(&mut s, "sketch.create", json!({"plane": plane, "name": name}));
        let points: Vec<[f64; 2]> = [0.0, 30.0, 60.0, 100.0].iter().zip(z).map(|(x, z)| [x * at.size, z * at.size]).collect();
        run(&mut s, "sketch.spline.fit_point", json!({"sketch": name, "points": points}));
        run(&mut s, "sketch.finish", json!({}));
        sections.push(json!({"sketch": name, "curves": ["s1"]}));
    }
    run(&mut s, "surface.loft", json!({"sections": sections, "name": "Loft", "body_name": "Sheet"}));
    s
}

fn extend(s: &mut Session, at: Placed, sides: &[[f64; 3]], mode: &str, distance: f64) {
    let edges: Vec<[f64; 3]> = sides.iter().map(|p| at.at(*p)).collect();
    run(s, "surface.extend", json!({"body": "Sheet", "edges": edges, "mode": mode, "distance": distance * at.size}));
}

/// The area of the sheet placed `at` with each of `features` (its sides and distance) extended Tangent,
/// as it is in the plain sheet's size.
fn area_of(at: Placed, features: &[(&[[f64; 3]], f64)]) -> f64 {
    let mut s = lofted(at);
    for (sides, d) in features {
        extend(&mut s, at, sides, "tangent", *d);
    }
    measured(&mut s).0 / (at.size * at.size)
}

/// #47172: two neighbouring sides in one Tangent extension, in either order. By hand, the corner taken
/// as flat; 0.81.0 refuses each of these.
#[test]
fn two_sides_at_a_corner_of_a_lofted_sheet_extend_together() {
    let rows = [
        ([FAR, RIGHT], 5.0, 13960.5),
        ([FAR, RIGHT], 12.0, 15818.0),
        ([FAR, RIGHT], 16.0, 16989.0),
        ([FAR, RIGHT], 20.0, 18247.0),
        ([RIGHT, FAR], 12.0, 15818.0),
        ([NEAR, LEFT], 1.0, 12988.73),
        ([NEAR, LEFT], 5.0, 13896.2),
        ([NEAR, LEFT], 12.0, 15598.9),
        ([NEAR, RIGHT], 5.0, 13904.8),
    ];
    for (sides, d, want) in rows {
        let got = area_of(PLAIN, &[(&sides, d)]);
        assert!(off(got, want) < 1e-3, "{sides:?} by {d}: {got}, by hand {want}");
    }
}

/// #47172: the same sides in two features, and one side twice. The second extension takes the whole side,
/// with the part the first one added to it: 0.81.0 left that part where it was, without a word (14550.59
/// for 14587.6, 15662.71 for 15818), and the corner of the far side extended twice (14583.95).
#[test]
fn a_side_an_extension_lengthened_is_extended_whole() {
    let past_far = [30.0, 132.0, 14.0];
    let one = |d| area_of(PLAIN, &[(&[FAR, RIGHT], d)]);
    let rows: [(&[(&[[f64; 3]], f64)], f64, f64); 5] = [
        (&[(&[FAR], 12.0), (&[RIGHT], 3.0)], 14587.6, 2e-4),
        (&[(&[FAR], 12.0), (&[RIGHT], 12.0)], one(12.0), 1e-5),
        (&[(&[RIGHT], 12.0), (&[FAR], 12.0)], 15818.0, 1e-3),
        (&[(&[NEAR], 12.0), (&[LEFT], 12.0)], 15598.9, 1e-3),
        // as 15 in one step
        (&[(&[FAR], 12.0), (&[past_far], 3.0)], 14589.67, 1e-4),
    ];
    for (features, want, within) in rows {
        let got = area_of(PLAIN, features);
        assert!(off(got, want) < within, "{features:?}: {got}, by hand {want}");
    }
}

/// #47172 at 1/100 and 100 times the size, turned (by the angle of the 3-4-5 triangle), and 10 m off.
#[test]
fn two_sides_at_a_corner_extend_at_any_size_and_place() {
    let places = [
        Placed { size: 0.01, ..PLAIN },
        Placed { size: 100.0, ..PLAIN },
        Placed { turn: [0.8, 0.6], ..PLAIN },
        Placed { far: [10_000.0, -10_000.0, 10_000.0], ..PLAIN },
    ];
    for at in places {
        let (size, turn) = (at.size, at.turn);
        let one = area_of(at, &[(&[FAR, RIGHT], 12.0)]);
        assert!(off(one, 15818.0) < 1e-3, "{size} times, turned {turn:?}: {one}");
        let two = area_of(at, &[(&[FAR], 12.0), (&[RIGHT], 3.0)]);
        assert!(off(two, 14587.6) < 2e-4, "{size} times, turned {turn:?}, in two features: {two}");
    }
}

/// An edge that runs on smoothly into another one is no side an extension lengthened: a line that ends in
/// an arc, trimmed in a curved sheet, is extended without the arc as before.
#[test]
fn an_edge_that_runs_on_into_an_arc_is_extended_alone() {
    let mut s = lofted(PLAIN);
    let under = json!({"origin": [0, 0, -50], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]});
    run(&mut s, "sketch.create", json!({"plane": under, "name": "Cut"}));
    run(&mut s, "sketch.slot.center_to_center", json!({"p0": [40, 60], "p1": [60, 60], "width": 30}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.extrude", json!({"sketch": "Cut", "distance": 100, "body_name": "Ring"}));
    run(&mut s, "surface.trim", json!({"body": "Sheet", "tool": {"body": "Ring"}, "keep": [50, 60, 0]}));
    let before = measured(&mut s).0;
    extend(&mut s, PLAIN, &[[50.0, 75.0, 0.0]], "tangent", 2.0);
    let added = measured(&mut s).0 - before;
    // the line is 20 long, a little more up and down the sheet: 41.449 in 0.80.0 and 0.81.0
    assert!((added - 41.449).abs() < 0.01, "{added}");
}

/// Design `name` of the fixtures, opened: its saved shape checked, then taken over by the rebuilt one.
fn rebuilt(name: &str) -> Session {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures").join(name);
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    let _ = s.settle_recheck(true);
    s
}

/// The side at x = 100 was extended by `d`, and the one at x = 0 stays.
fn is_right(s: &mut Session, d: f64, what: &str) {
    let (area, [x0, _, _, x1, _, _]) = measured(s);
    assert!(x0.abs() < 1e-3 && (x1 - 100.0 - d).abs() < 1e-3, "{what}: x from {x0} to {x1}, {area} mm2");
    let doubt = said(s, "Extend2");
    assert!(!doubt.contains("different edge"), "{what}: {doubt}");
}

/// #47172: `extend-side-then-side-beside-it-*.sc` is the lofted sheet, its side y = 120 extended by 12 and then, in a
/// second feature, its side x = 100 by 3, both Tangent, saved by `solidcraft-cli run --save`. 0.80.0
/// numbered the sides of a sheet in four edges, 0.81.0 those of one in six: the saved pick's number is
/// that of the side x = 0 now. It stays on the side picked: as opened, rebuilt, undone and edited.
#[test]
fn a_saved_extension_keeps_the_side_that_was_picked() {
    for (version, was) in [("0.80.0", 14_865.977), ("0.81.0", 14_550.586)] {
        let mut s = rebuilt(&format!("extend-side-then-side-beside-it-{version}.sc"));
        let (area, _) = measured(&mut s);
        assert!(off(area, was) < 1e-6 || off(area, 14587.6) < 2e-4, "{version}, opened: {area}");
        run(&mut s, "timeline.edit", json!({"feature": "Extend2", "set": {"distance": 4}}));
        run(&mut s, "timeline.edit", json!({"feature": "Extend2", "set": {"distance": 3}}));
        is_right(&mut s, 3.0, &format!("{version}, edited and back"));
        // the side picked, in the feature and in its Edit window
        for d in [4.0, 12.0] {
            run(&mut s, "timeline.edit", json!({"feature": "Extend2", "set": {"distance": d}}));
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.redo", json!({}));
            let fresh = solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap();
            is_right(&mut Session::new(fresh), d, &format!("{version}, {d}"));
        }
        let fresh = solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap();
        let (area, _) = measured(&mut Session::new(fresh));
        assert!(off(area, 15818.0) < 1e-3, "{version}, 12 and 12: {area}");
    }
}

/// #47172: a third feature, the side y = 0 by 5, after the two of the test above
/// (`extend-three-sides-in-turn-*.sc`). The second one leaves other edges now than in the version that
/// saved the design, so the third one's pick has another number too: it is on the side picked, or the
/// feature says that it may not be.
#[test]
fn a_saved_third_extension_is_on_its_side_or_says_so() {
    for version in ["0.80.0", "0.81.0"] {
        let s = rebuilt(&format!("extend-three-sides-in-turn-{version}.sc"));
        let mut fresh = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
        let (area, [x0, y0, _, x1, ..]) = measured(&mut fresh);
        let third = said(&mut fresh, "Extend3");
        let on_its_side = (y0 + 5.0).abs() < 0.05 && x0.abs() < 1e-3;
        assert!(on_its_side || third.contains("different edge"), "{version}: {area}, y from {y0}, x {x0} to {x1}, {third}");
        is_right(&mut fresh, 3.0, version);
    }
}

/// #47172: both sides in one feature, saved by 0.80.0 (12 mm) and by 0.81.0 (11 mm, one it builds). They
/// build again, on the same sides, 12 mm as by hand.
#[test]
fn a_saved_extension_of_two_sides_builds_again() {
    for version in ["0.80.0", "0.81.0"] {
        let s = rebuilt(&format!("extend-two-sides-at-a-corner-{version}.sc"));
        let mut fresh = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
        run(&mut fresh, "timeline.edit", json!({"feature": "Extend1", "set": {"distance": 12}}));
        assert!(!said(&mut fresh, "Extend1").contains("different edge"));
        let (area, [x0, .., x1, y1, _]) = measured(&mut fresh);
        assert!(off(area, 15818.0) < 1e-3, "{version}: {area}");
        assert!(x0.abs() < 1e-3 && (x1 - 112.0).abs() < 1e-2 && (y1 - 132.0).abs() < 1e-2, "{version}: {x0}, {x1}, {y1}");
    }
}

/// #47172: a third feature, 1 mm, on a side after two others (12 mm, then 3 mm), with the name and the box
/// that 0.81.0 saved for it (`solidcraft-cli run --save`). That version left a piece of the second side
/// behind, so the sides had other numbers there: after x = 0 and then y = 120, the side x = 100 was `~2`, which is
/// the side y = 0 now. Each stays on the side picked, without a doubt told.
#[test]
fn a_third_side_picked_in_0_81_0_stays_the_side_picked() {
    let z12 = [-8.134_117_196_143_594, 12.618_342_056_778_012];
    let far12 = [-13.667_809_674_956_871, 19.663_742_348_505_44];
    let near12 = [-8.034_510_618_431_64, 10.527_983_218_263_968];
    let (x, y, still) = ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0; 3]);
    let rows = [
        ([LEFT, FAR, NEAR], 1, x, [-12.0, 0.0, 100.0, 123.0], z12),
        ([LEFT, FAR, RIGHT], 2, still, [-12.0, 0.0, 100.0, 123.0], z12),
        ([RIGHT, FAR, NEAR], 1, x, [0.0, 0.0, 112.0, 123.0], z12),
        ([RIGHT, FAR, LEFT], 2, still, [0.0, 0.0, 112.0, 123.0], z12),
        ([NEAR, RIGHT, LEFT], 3, y, [0.0, -12.0, 103.000_134, 120.0], near12),
        ([FAR, RIGHT, LEFT], 2, y, [0.0, 0.0, 103.000_134, 132.0], far12),
        ([FAR, LEFT, RIGHT], 2, still, [-3.0, 0.0, 100.0, 132.0], far12),
        ([NEAR, LEFT, RIGHT], 3, still, [-3.0, -12.0, 100.0, 120.0], near12),
    ];
    for (sides, number, dir, [x0, y0, x1, y1], [z0, z1]) in rows {
        let mut s = lofted(PLAIN);
        for (side, d) in sides.iter().zip([12.0, 3.0, 1.0]) {
            extend(&mut s, PLAIN, &[*side], "tangent", d);
        }
        let mut saved: Value = serde_json::from_str(&s.doc.to_json()).unwrap();
        let third = saved["features"].as_array_mut().unwrap().iter_mut().find(|f| f["name"] == "Extend3").unwrap();
        third["edge_names"] = json!([format!("F6:face:0~{number}")]);
        third["edge_refs"] = json!([{"dir": dir, "min": [x0, y0, z0], "max": [x1, y1, z1]}]);
        let mut s = Session::new(solidcraft_doc::Document::from_json(&saved.to_string()).unwrap());
        let (_, now) = measured(&mut s);
        let [_, _, picked] = sides;
        let mut want = [x0, y0, x1, y1];
        for (side, i, out) in [(LEFT, 0, -1.0), (NEAR, 1, -1.0), (RIGHT, 2, 1.0), (FAR, 3, 1.0)] {
            if picked == side {
                want[i] += out;
            }
        }
        let got = [now[0], now[1], now[3], now[4]];
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.05), "{sides:?}: {got:?}, not {want:?}");
        let doubt = said(&mut s, "Extend3");
        assert!(!doubt.contains("different edge"), "{sides:?}: {doubt}");
    }
}

/// The issue's torus sheet (#47173): radii 20 and 10, 90 degrees round its tube and a quarter turn.
fn torus(size: f64, turn: bool) -> Session {
    let mut s = Session::default();
    // turned a quarter about z: the half plane of the arc is y's, not x's
    let x_dir = if turn { [0, 1, 0] } else { [1, 0, 0] };
    run(&mut s, "sketch.create", json!({"name": "S", "plane": {"origin": [0, 0, 0], "x_dir": x_dir, "y_dir": [0, 0, 1]}}));
    let k = |p: [f64; 2]| p.map(|v| v * size);
    let (a, m, z) = ([27.66044443118978, -6.4278760968653925], [29.961946980917453, 0.8715574274765816], [26.427876096865393, 7.66044443118978]);
    run(&mut s, "sketch.arc.three_point", json!({"start": k(a), "through": k(m), "end": k(z)}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.revolve", json!({"sketch": "S", "curves": ["a1"], "axis": "Z", "angle": 90, "body_name": "Sheet"}));
    s
}

/// #47173: a circle of the torus sheet and then its straight-cut side, Natural, which 0.81.0 refuses at
/// some distances with a coordinate out of range. By hand, the side met all along or, said in the
/// feature, at its middle as 0.80.0 has it: one or the other, every 0.1 mm from 11 to 13 and at the
/// sizes and turned.
#[test]
fn a_torus_sheet_extends_past_a_circle_and_a_side_at_every_distance() {
    let lower = [19.558_887_827_927_972, -19.558_887_827_927_97, -6.427_876_096_865_392_5];
    let side = [29.961_946_980_917_453, 0.0, 0.871_557_427_476_581_6];
    let area = |size: f64, turn: bool, d: f64| {
        let mut s = torus(size, turn);
        let at = |[x, y, z]: [f64; 3]| (if turn { [-y, x, z] } else { [x, y, z] }).map(|v| v * size);
        run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [at(lower), at(side)], "mode": "natural", "distance": d * size}));
        (measured(&mut s).0 / (size * size), said(&mut s, "Extend1"))
    };
    for (d, along, middle) in [(11.5, 1446.34, 1412.11), (12.0, 1481.00, 1442.72), (13.5, 1587.97, 1534.75)] {
        for (size, turn) in [(1.0, false), (1.0, true), (0.01, false), (100.0, false)] {
            let (got, said) = area(size, turn, d);
            let at_middle = off(got, middle) < 1e-5 && said.contains("at its middle only");
            assert!(at_middle || (off(got, along) < 1e-4 && said.is_empty()), "{d}, {size} times, turned {turn}: {got} {said}");
        }
    }
    // in between, either area runs on almost evenly from one of these to the next
    let known = [(11.0, 1412.081, 1381.527), (11.5, 1446.342, 1412.113), (12.0, 1481.005, 1442.717), (13.0, 1551.751, 1504.022)];
    for tenth in 110..=130 {
        let d = f64::from(tenth) / 10.0;
        let (got, said) = area(1.0, false, d);
        let (from, to) = known.iter().zip(known.iter().skip(1)).find(|(_, to)| d <= to.0).unwrap();
        let at = (d - from.0) / (to.0 - from.0);
        let (along, middle) = (from.1 + at * (to.1 - from.1), from.2 + at * (to.2 - from.2));
        let want = if said.contains("at its middle only") { middle } else { along };
        assert!((got - want).abs() < 0.2, "{d}: {got} for {want}, {said}");
    }
}

/// #47173: `extend-torus-circle-and-side-0.80.0.sc`, 12 mm, saved by 0.80.0. It opens and builds again.
#[test]
fn a_saved_torus_extension_builds_again() {
    let s = rebuilt("extend-torus-circle-and-side-0.80.0.sc");
    let mut fresh = Session::new(solidcraft_doc::Document::from_json(&s.doc.to_json()).unwrap());
    let (area, _) = measured(&mut fresh);
    let _ = said(&mut fresh, "Extend1");
    assert!(off(area, 1442.72) < 1e-5 || off(area, 1481.0) < 1e-4, "{area}");
}

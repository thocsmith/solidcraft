//! Edges picked for a surface feature, found again after a change before it: silent when they are
//! certainly the edges picked, said in the feature's result when they may not be (#37158). The
//! edge used is the one the name gives either way, as before.
//!
//! The free edges of a sheet with one face share a name and are numbered along the axis their
//! middles spread widest on, so each case works out which edge has the picked one's number.

use serde_json::Value;
use solidcraft_derive::json;
use solidcraft_doc::Document;

use crate::Session;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    match s.execute(id, &p) {
        Ok(v) => v,
        Err(e) => panic!("{id} {p}: {e}"),
    }
}

fn set(s: &mut Session, name: &str, value: &str) {
    let r = run(s, "parameters.change", json!({"name": name, "expression": value}));
    assert_eq!(r["errors"], json!([]), "{name} = {value}: {r}");
}

/// What feature `name` warns of now, empty for nothing.
fn said(s: &mut Session, name: &str) -> String {
    let r = run(s, "timeline.inspect", json!({"feature": name}));
    assert!(r["error"].is_null(), "{r}");
    r["warning"].as_str().unwrap_or_default().to_string()
}

/// The box of body `name`: its low corner, then its high one.
fn bounds(s: &mut Session, name: &str) -> [f64; 6] {
    let m = run(s, "inspect.measure", json!({}));
    let b = m["bodies"].as_array().and_then(|all| all.iter().find(|b| b["name"] == name)).cloned().unwrap_or_default();
    std::array::from_fn(|i| b["bbox"][if i < 3 { "min" } else { "max" }][i % 3].as_f64().unwrap_or(f64::NAN))
}

fn assert_bounds(s: &mut Session, name: &str, want: [f64; 6]) {
    let got = bounds(s, name);
    assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-6), "{name}: {got:?}, not {want:?}");
}

fn saved_and_opened(s: &Session, change: impl FnOnce(&mut Value)) -> Session {
    let mut saved: Value = serde_json::from_str(&s.doc.to_json()).unwrap();
    change(&mut saved);
    Session::new(Document::from_json(&saved.to_string()).unwrap())
}

/// An upright sheet W wide (100) and H high (60) standing at height z0 (0), from (0, 0, z0).
fn upright(s: &mut Session) {
    for (name, value) in [("W", "100 mm"), ("H", "60 mm"), ("z0", "0 mm")] {
        run(s, "parameters.add", json!({"name": name, "expression": value}));
    }
    run(s, "sketch.create", json!({"plane": "XY", "offset": "z0", "name": "Foot"}));
    let made = run(s, "sketch.line", json!({"points": [[0, 0], ["W", 0]]}));
    run(s, "sketch.finish", json!({}));
    let curves = made["created"]["curves"].clone();
    run(s, "surface.extrude", json!({"sketch": "Foot", "curves": curves, "distance": "H", "body_name": "Sheet"}));
}

/// The upright sheet, 10 mm added past its top edge.
fn extended() -> Session {
    let mut s = Session::default();
    upright(&mut s);
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[50, 0, 60]], "distance": "10 mm"}));
    assert_eq!(said(&mut s, "Extend1"), "");
    s
}

const FLIPPED: &str = "may be on a different edge than was picked: [50, 0, 60] (now the edge through [100, 0, 70]); check it, or pick it again";

/// Moved or stretched, the sheet carries the pick with it onto the top edge: nothing is said, and
/// the 10 mm are at the top.
#[test]
fn a_sheet_moved_or_stretched_says_nothing() {
    let mut s = extended();
    for (w, h, z0) in [(100.0, 60.0, 20.0), (100.0, 60.0, 60.0), (200.0, 60.0, 0.0), (70.0, 60.0, 5.0), (100.0, 99.0, 0.0), (100.0, 30.0, -40.0)] {
        // Wide, high, placed: the sheet stays wider than high at every step.
        set(&mut s, "H", "20 mm");
        set(&mut s, "W", &format!("{w} mm"));
        set(&mut s, "H", &format!("{h} mm"));
        set(&mut s, "z0", &format!("{z0} mm"));
        assert_eq!(said(&mut s, "Extend1"), "", "{w} by {h} at {z0}");
        assert_bounds(&mut s, "Sheet", [0.0, 0.0, z0, w, 0.0, z0 + h + 10.0]);
    }
}

/// Wider than high, the edges are numbered left, bottom, top, right; higher than wide, bottom,
/// left, right, top. So past 100 mm the top edge's number is the right-hand edge's, which is
/// extended as before (to x = 110), and the extension says so, also when the design is saved and
/// opened. Back below, it says nothing.
#[test]
fn an_extension_whose_edge_number_went_to_another_edge_says_so() {
    let mut s = extended();
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 110.0, 0.0, 140.0]);
    assert_eq!(said(&mut s, "Extend1"), FLIPPED);
    let mut again = saved_and_opened(&s, |_| {});
    set(&mut again, "H", "141 mm");
    assert_eq!(said(&mut again, "Extend1"), FLIPPED.replace("70]", "70.5]"));
    set(&mut s, "H", "60 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 70.0]);
    assert_eq!(said(&mut s, "Extend1"), "");
}

/// Narrowed to 50 mm the sheet is higher than wide, so the number is the right-hand edge's, and
/// the pick lies on that edge's very end. Lying on it there is no proof: the corner is on the top
/// edge as well.
#[test]
fn a_pick_left_at_a_corner_is_not_taken_for_its_edge() {
    let mut s = extended();
    set(&mut s, "W", "50 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 60.0, 0.0, 60.0]);
    assert_eq!(said(&mut s, "Extend1"), "may be on a different edge than was picked: [50, 0, 60]; check it, or pick it again");
}

/// A design saved before places were kept has only the names: it builds as it did and says
/// nothing until its edge is picked again.
#[test]
fn a_design_saved_without_places_builds_as_it_did() {
    let s = extended();
    let mut old = saved_and_opened(&s, |doc| {
        for feature in doc["features"].as_array_mut().unwrap() {
            feature.as_object_mut().unwrap().remove("edge_refs");
        }
    });
    set(&mut old, "H", "140 mm");
    assert_bounds(&mut old, "Sheet", [0.0, 0.0, 0.0, 110.0, 0.0, 140.0]);
    assert_eq!(said(&mut old, "Extend1"), "");
    // An edit of something else has no place to keep, and keeps none.
    run(&mut old, "timeline.edit", json!({"feature": "Extend1", "set": {"distance": "5 mm"}}));
    let refs = |s: &Session| s.doc.features.iter().find(|f| f.name == "Extend1").unwrap().edge_refs.clone();
    assert!(refs(&old).is_empty());
    run(&mut old, "timeline.edit", json!({"feature": "Extend1", "set": {"edges": [[50, 0, 140]]}}));
    assert_eq!(refs(&old).len(), 1);
    set(&mut old, "H", "60 mm");
    // Numbered fourth when picked, and that is the right-hand edge again.
    assert_bounds(&mut old, "Sheet", [0.0, 0.0, 0.0, 105.0, 0.0, 60.0]);
    assert!(said(&mut old, "Extend1").contains("[50, 0, 140] (now the edge through [100, 0, 30])"));
}

/// An edit that leaves the pick alone keeps the place with the name, so the warning stays; the
/// edge picked again is kept where it is now, and the warning goes.
#[test]
fn an_edit_keeps_the_place_until_the_edge_is_picked_again() {
    let mut s = extended();
    let refs = |s: &Session| s.doc.features.iter().find(|f| f.name == "Extend1").unwrap().edge_refs.clone();
    // The heights of the sheet's box and how far along x the edge runs, to 1e-6.
    let place = |s: &Session| refs(s).iter().map(|r| [r.min.z, r.max.z, r.dir.x.abs()].map(|v| (v * 1e6).round() / 1e6)).collect::<Vec<_>>();
    let picked = refs(&s);
    assert_eq!(place(&s), [[0.0, 60.0, 1.0]]);
    set(&mut s, "H", "140 mm");
    run(&mut s, "timeline.edit", json!({"feature": "Extend1", "set": {"distance": "5 mm"}}));
    assert_eq!(refs(&s), picked);
    assert_eq!(said(&mut s, "Extend1"), FLIPPED);
    run(&mut s, "timeline.edit", json!({"feature": "Extend1", "set": {"edges": [[50, 0, 140]]}}));
    assert_eq!(place(&s), [[0.0, 140.0, 1.0]]);
    assert_eq!(said(&mut s, "Extend1"), "");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 145.0]);
}

/// A flat sheet 60 deep and `W` wide (100) with a step at `N` (40): the riser, x = N from y = 30
/// to 60, extended by 5 mm. Its outline changes and the riser's place in the sheet's box with it,
/// so the riser is told from the other edges that run as it does. The edges by the x of their
/// middles: left (0), top (N/2), riser (N), bottom (W/2), tread ((N + W)/2), right (W).
#[test]
fn a_step_is_followed_while_it_is_the_nearest_edge_of_its_direction() {
    let build = || {
        let mut s = Session::default();
        run(&mut s, "parameters.add", json!({"name": "W", "expression": "100 mm"}));
        run(&mut s, "parameters.add", json!({"name": "N", "expression": "40 mm"}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
        run(&mut s, "sketch.line", json!({"points": [[0, 0], ["W", 0], ["W", 30], ["N", 30], ["N", 60], [0, 60]], "closed": true}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
        run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[40, 45, 0]], "distance": "5 mm"}));
        s
    };
    let area = |s: &mut Session| run(s, "inspect.measure", json!({}))["total"]["area_mm2"].as_f64().unwrap_or(f64::NAN);
    let mut s = build();
    // The riser moved to 44: third still. 100 * 30 + 44 * 30, and 5 * 30 past the riser.
    set(&mut s, "N", "44 mm");
    assert!((area(&mut s) - 4470.0).abs() < 1e-6);
    assert_eq!(said(&mut s, "Extend1"), "");
    // At 55 the bottom edge (50) is third and is extended: 100 * 30 + 55 * 30 + 5 * 100. The
    // riser runs as the picked edge did and is nearer, so this is not it.
    set(&mut s, "N", "55 mm");
    assert!((area(&mut s) - 5150.0).abs() < 1e-6);
    assert!(said(&mut s, "Extend1").contains("[40, 45, 0] (now the edge through [50, 0, 0])"));
    // The sheet widened: the pick is still on the riser.
    let mut s = build();
    set(&mut s, "W", "200 mm");
    assert_eq!(said(&mut s, "Extend1"), "");
    // Narrowed to 45 it is deeper than wide, and the third edge by y is the left one, which runs as
    // the riser does: the pick is still on the riser, so this is not it.
    let mut s = build();
    set(&mut s, "W", "45 mm");
    assert_bounds(&mut s, "Sheet", [-5.0, 0.0, 0.0, 45.0, 60.0, 0.0]);
    assert!(said(&mut s, "Extend1").contains("[40, 45, 0] (now the edge through [0, 30, 0])"));
}

/// A boundary surface keeps its picks the same way: a strip from a sketched line at z = 200 to the
/// sheet's top edge.
#[test]
fn a_boundary_surface_through_another_edge_says_so() {
    let mut s = Session::default();
    upright(&mut s);
    run(&mut s, "sketch.create", json!({"plane": "XY", "offset": "200 mm", "name": "Over"}));
    let made = run(&mut s, "sketch.line", json!({"points": [[0, 30], [100, 30]]}));
    run(&mut s, "sketch.finish", json!({}));
    let over = made["created"]["curves"].clone();
    let u = json!([{"sketch": "Over", "curves": over}, {"body": "Sheet", "edges": [[50, 0, 60]]}]);
    let made = run(&mut s, "surface.boundary", json!({"u": u, "body_name": "Strip"}));
    assert!(made["warning"].is_null(), "{made}");
    let feature = s.doc.features.last().unwrap().name.clone();
    set(&mut s, "H", "90 mm");
    assert_eq!(said(&mut s, &feature), "");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 90.0, 100.0, 30.0, 200.0]);
    // Through the right-hand edge now, which starts at z = 0.
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 0.0, 100.0, 30.0, 200.0]);
    assert_eq!(said(&mut s, &feature), FLIPPED);
}

/// A patch over the open top of a tube of four walls, L long (10), 6 wide and C high (3). Each wall
/// numbers its own two rims, so the patch follows the top at any height. With a name that finds no
/// edge the pick's point is used, as before: said once the tube is another size, silent while it is
/// as it was when picked.
#[test]
fn a_patch_says_when_a_name_finds_no_edge() {
    let mut s = Session::default();
    for (name, value) in [("L", "10 mm"), ("C", "3 mm")] {
        run(&mut s, "parameters.add", json!({"name": name, "expression": value}));
    }
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "R"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], ["L", 0], ["L", 6], [0, 6]], "closed": true}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.extrude", json!({"sketch": "R", "distance": "C", "body_name": "Walls"}));
    let edges = json!([[5, 0, 3], [10, 3, 3], [5, 6, 3], [0, 3, 3]]);
    run(&mut s, "surface.patch", json!({"edges": edges, "body": "Walls", "body_name": "Top"}));
    let kept = s.doc.features.iter().find(|f| f.name == "Patch1").unwrap();
    assert_eq!((kept.edge_names.len(), kept.edge_refs.iter().filter(|r| r.is_kept()).count()), (4, 4));
    let mut lost = saved_and_opened(&s, |doc| {
        let patch = doc["features"].as_array_mut().unwrap().iter_mut().find(|f| f["name"] == "Patch1").unwrap();
        patch["edge_names"][0] = json!("F99:side:gone");
    });
    for c in ["20 mm", "5 mm", "3 mm"] {
        set(&mut s, "C", c);
        assert_eq!(said(&mut s, "Patch1"), "", "C = {c}");
    }
    run(&mut lost, "timeline.edit", json!({"feature": "Patch1", "set": {"continuity": {}}}));
    assert_eq!(said(&mut lost, "Patch1"), "");
    set(&mut lost, "L", "12 mm");
    assert_bounds(&mut lost, "Top", [0.0, 0.0, 3.0, 12.0, 6.0, 3.0]);
    assert_eq!(
        said(&mut lost, "Patch1"),
        "the edge picked is no longer found by its name, so the edge at the point is used: [5, 0, 3]; check it, or pick it again"
    );
}

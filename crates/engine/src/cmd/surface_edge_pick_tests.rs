//! Edges picked for a surface feature or a path, after a change before it: silent when they are
//! certainly the edges picked, said in the feature's result when they may not be (#37158). The
//! edge used is the one the name gives, or for the features that go by the point the one there,
//! as before.
//!
//! The free edges of a sheet with one face share a name and are numbered along the axis their
//! middles spread widest on, so each case works out which edge has the picked one's number. A pick
//! also keeps which it was of the edges that run its way, and is followed by that where it is no longer
//! on the edge with the number and the sheet can't have been turned; a design saved without it
//! ([`unranked`]) goes by the number.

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

/// `s` saved without the ranks of its picked edges, as 0.72.0 leaves a design it has saved, and opened.
fn unranked(s: &Session) -> Session {
    saved_and_opened(s, |doc| {
        for feature in doc["features"].as_array_mut().unwrap() {
            for place in feature.get_mut("edge_refs").and_then(Value::as_array_mut).into_iter().flatten() {
                place.as_object_mut().unwrap().remove("rank");
            }
        }
    })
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

/// The upright sheet with the side at `pick` extended by 10 mm.
fn extended_at(pick: [f64; 3]) -> Session {
    let mut s = Session::default();
    upright(&mut s);
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [pick], "distance": "10 mm"}));
    s
}

/// Each of the four sides extended stays that side when the sheet is made higher than wide, narrower
/// than high, or both, and says nothing; so it does when the design is saved and opened, and back
/// at 100 by 60. `grown` is how far each side of the box goes out: left, foot, right, top.
#[test]
fn a_side_stays_that_side_whatever_the_proportions() {
    for (pick, grown) in [
        ([50.0, 0.0, 60.0], [0.0, 0.0, 0.0, 10.0]),
        ([50.0, 0.0, 0.0], [0.0, 10.0, 0.0, 0.0]),
        ([0.0, 0.0, 30.0], [10.0, 0.0, 0.0, 0.0]),
        ([100.0, 0.0, 30.0], [0.0, 0.0, 10.0, 0.0]),
    ] {
        let mut s = extended_at(pick);
        let [left, foot, right, top] = grown;
        for (w, h) in [(100.0, 140.0), (50.0, 140.0), (50.0, 60.0), (50.0, 70.0), (100.0, 100.0), (300.0, 20.0), (100.0, 60.0)] {
            set(&mut s, "W", &format!("{w} mm"));
            set(&mut s, "H", &format!("{h} mm"));
            assert_bounds(&mut s, "Sheet", [-left, 0.0, -foot, w + right, 0.0, h + top]);
            assert_eq!(said(&mut s, "Extend1"), "", "{pick:?}, {w} by {h}");
        }
        let mut again = saved_and_opened(&s, |_| {});
        set(&mut again, "H", "140 mm");
        assert_bounds(&mut again, "Sheet", [-left, 0.0, -foot, 100.0 + right, 0.0, 140.0 + top]);
        assert_eq!(said(&mut again, "Extend1"), "", "{pick:?}, saved and opened");
    }
}

/// Still wider than high, the sheet narrowed to exactly the pick leaves it on the corner, as near to
/// the right-hand side as to the top: the top is extended, as it is a little wider or narrower.
#[test]
fn a_pick_left_on_a_corner_extends_its_own_side() {
    let mut s = Session::default();
    upright(&mut s);
    set(&mut s, "H", "30 mm");
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[50, 0, 30]], "distance": "10 mm"}));
    for w in [51.0, 50.0, 49.0] {
        set(&mut s, "W", &format!("{w} mm"));
        assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, w, 0.0, 40.0]);
        assert_eq!(said(&mut s, "Extend1"), "", "W = {w}");
    }
}

/// Without a rank an edge goes by its number. Wider than high, the edges are numbered left, bottom,
/// top, right; higher than wide, bottom, left, right, top. So past 100 mm the top edge's number is
/// the right-hand edge's, which is extended as before (to x = 110), and the extension says so, also
/// when the design is saved and opened. Back below, it says nothing.
#[test]
fn an_extension_whose_edge_number_went_to_another_edge_says_so() {
    let mut s = unranked(&extended());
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
    let mut s = unranked(&extended());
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
    // Numbered fourth when picked, which is the right-hand edge at 60: but it was the upper of two.
    set(&mut old, "H", "60 mm");
    assert_bounds(&mut old, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 65.0]);
    assert_eq!(said(&mut old, "Extend1"), "");
}

/// `sheet-sides-by-number-0.72.0.sc`, saved by SolidCraft 0.72.0 (`solidcraft-cli run --save`): the
/// upright sheet with 10 mm added past its top edge (`Top`), and from y = 200 a flat one 100 by 60
/// with a riser at x = N (40), extended by 5 mm (`Riser`). It is built as 0.72.0 builds it, by the
/// edges' numbers, at H = 140 (the right-hand edge) and at N = 55 (the foot, 100 * 30 + 55 * 30 + 5 * 100).
/// The edge picked again is followed from then on.
#[test]
fn a_design_saved_by_0_72_0_goes_by_the_numbers_until_an_edge_is_picked_again() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/sheet-sides-by-number-0.72.0.sc");
    let mut s = Session::default();
    run(&mut s, "doc.open", json!({"path": path}));
    let step = |s: &mut Session| {
        let m = run(s, "inspect.measure", json!({}));
        m["bodies"].as_array().unwrap().iter().find(|b| b["name"] == "Step").unwrap()["area_mm2"].as_f64().unwrap()
    };
    assert_bounds(&mut s, "Upright", [0.0, 0.0, 0.0, 100.0, 0.0, 70.0]);
    assert!((step(&mut s) - 4350.0).abs() < 1e-6);
    set(&mut s, "H", "140 mm");
    set(&mut s, "N", "55 mm");
    assert_bounds(&mut s, "Upright", [0.0, 0.0, 0.0, 110.0, 0.0, 140.0]);
    assert!((step(&mut s) - 5150.0).abs() < 1e-6);
    run(&mut s, "timeline.edit", json!({"feature": "Top", "set": {"edges": [[50, 0, 140]]}}));
    run(&mut s, "timeline.edit", json!({"feature": "Riser", "set": {"edges": [[55, 245, 0]]}}));
    set(&mut s, "H", "60 mm");
    set(&mut s, "N", "40 mm");
    assert_bounds(&mut s, "Upright", [0.0, 0.0, 0.0, 100.0, 0.0, 70.0]);
    // 100 * 30 + 40 * 30 + 5 * 30.
    assert!((step(&mut s) - 4350.0).abs() < 1e-6);
    for feature in ["Top", "Riser"] {
        assert_eq!(said(&mut s, feature), "", "{feature}");
    }
}

/// An edit that leaves the pick alone keeps the place with the name, so the warning stays; the
/// edge picked again is kept where it is now, and the warning goes.
#[test]
fn an_edit_keeps_the_place_until_the_edge_is_picked_again() {
    let mut s = unranked(&extended());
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
    assert!(picked.iter().all(|r| r.rank.is_none()) && refs(&s).iter().all(|r| r.rank.is_some()));
    assert_eq!(said(&mut s, "Extend1"), "");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 145.0]);
}

/// A flat sheet 60 deep and `W` wide (100) with a step at `N` (40): the riser, x = N from y = 30
/// to 60, extended by 5 mm. Its outline changes and the riser's place in the sheet's box with it,
/// so the riser is told from the other edges that run as it does. The edges by the x of their
/// middles: left (0), top (N/2), riser (N), bottom (W/2), tread ((N + W)/2), right (W). Of the
/// three that run as the riser does, it is the second whatever N and W are.
#[test]
fn a_step_is_followed_by_its_place_among_the_edges_that_run_its_way() {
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
    // At 55 the bottom edge (50) has the riser's number, but the riser is extended: 100 * 30 + 55 * 30
    // and 5 * 30.
    set(&mut s, "N", "55 mm");
    assert!((area(&mut s) - 4800.0).abs() < 1e-6);
    assert_eq!(said(&mut s, "Extend1"), "");
    // At 90 it is the riser still, 100 * 30 + 90 * 30 + 5 * 30; but the left edge is nearer to where
    // the riser was, so that it is the one picked is not certain.
    set(&mut s, "N", "90 mm");
    assert!((area(&mut s) - 5850.0).abs() < 1e-6);
    assert!(said(&mut s, "Extend1").contains("[40, 45, 0] (now the edge through [90, 45, 0])"));
    // By the number, at 55: 100 * 30 + 55 * 30 + 5 * 100. The riser runs as the picked edge did
    // and is nearer, so this is not it.
    let mut s = unranked(&build());
    set(&mut s, "N", "55 mm");
    assert!((area(&mut s) - 5150.0).abs() < 1e-6);
    assert!(said(&mut s, "Extend1").contains("[40, 45, 0] (now the edge through [50, 0, 0])"));
    // The sheet widened: the pick is still on the riser.
    let mut s = build();
    set(&mut s, "W", "200 mm");
    assert_eq!(said(&mut s, "Extend1"), "");
    // Narrowed to 48 it is deeper than wide, and the third edge by y is the left one: the riser is
    // extended, 48 * 30 + 40 * 30 + 5 * 30.
    let mut s = build();
    set(&mut s, "W", "48 mm");
    assert!((area(&mut s) - 2790.0).abs() < 1e-6);
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 48.0, 60.0, 0.0]);
    assert_eq!(said(&mut s, "Extend1"), "");
    // By the number it is the left one, which runs as the riser does: the pick is still on the
    // riser, so this is not it.
    let mut s = unranked(&build());
    set(&mut s, "W", "48 mm");
    assert_bounds(&mut s, "Sheet", [-5.0, 0.0, 0.0, 48.0, 60.0, 0.0]);
    assert!(said(&mut s, "Extend1").contains("[40, 45, 0] (now the edge through [0, 30, 0])"));
}

/// A boundary surface keeps its picks the same way: a strip from a sketched line at z = 200 to the
/// sheet's top edge, at any height. By the number it is through the right-hand edge past 100 mm,
/// and says so.
#[test]
fn a_boundary_surface_follows_its_edge() {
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
    let old = unranked(&s);
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 140.0, 100.0, 30.0, 200.0]);
    assert_eq!(said(&mut s, &feature), "");
    // Through the right-hand edge now, which starts at z = 0.
    let mut s = old;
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

/// An edge that took the number but runs across the picked one is not it, however near the pick:
/// the pick in the middle of the top edge ends up on the right-hand edge itself once the sheet is
/// half as wide and then higher; a pick 0.1 from the corner stays within a pick's reach of it.
#[test]
fn an_edge_that_runs_across_the_picked_one_is_not_it() {
    let mut s = unranked(&extended());
    set(&mut s, "W", "50 mm");
    set(&mut s, "H", "70 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 60.0, 0.0, 70.0]);
    assert_eq!(said(&mut s, "Extend1"), "may be on a different edge than was picked: [50, 0, 60]; check it, or pick it again");
    let mut s = Session::default();
    upright(&mut s);
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[99.9, 0, 60]], "distance": "10 mm"}));
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 70.0]);
    let mut old = unranked(&s);
    set(&mut old, "H", "140 mm");
    assert_bounds(&mut old, "Sheet", [0.0, 0.0, 0.0, 110.0, 0.0, 140.0]);
    assert!(said(&mut old, "Extend1").contains("[99.9, 0, 60]"));
    // With its rank it is the top edge still.
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 150.0]);
    assert_eq!(said(&mut s, "Extend1"), "");
}

/// A pick on the corner takes the right-hand edge and its name, so it is followed and judged as any
/// other: that edge stays the one extended. By its number, the fourth, it is the top edge past
/// 100 mm high.
#[test]
fn a_pick_on_a_corner_is_judged_by_the_edge_it_took() {
    let mut s = Session::default();
    upright(&mut s);
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[100, 0, 60]], "distance": "10 mm"}));
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 110.0, 0.0, 60.0]);
    assert_eq!(said(&mut s, "Extend1"), "");
    let old = unranked(&s);
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 110.0, 0.0, 140.0]);
    assert_eq!(said(&mut s, "Extend1"), "");
    let mut s = old;
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 150.0]);
    assert!(said(&mut s, "Extend1").contains("[100, 0, 60] (now the edge through [50, 0, 140])"));
}

/// Upright walls H high (60) over a line through `points`, and a strip from the top of the wall at
/// x = 40, y from 0 to 30, to a line at x = -50, z = 300.
fn strip_from_walls(name: &str, value: &str, points: Value) -> Session {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": name, "expression": value}));
    run(&mut s, "parameters.add", json!({"name": "H", "expression": "60 mm"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Foot"}));
    let made = run(&mut s, "sketch.line", json!({"points": points}));
    run(&mut s, "sketch.finish", json!({}));
    let curves = made["created"]["curves"].clone();
    run(&mut s, "surface.extrude", json!({"sketch": "Foot", "curves": curves, "distance": "H", "body_name": "Walls"}));
    strip(&mut s, "Walls", [40.0, 15.0, 60.0], "300 mm", |s| run(s, "sketch.line", json!({"points": [[-50, 0], [-50, 30]]})));
    assert_bounds(&mut s, "Strip", [-50.0, 0.0, 60.0, 40.0, 30.0, 300.0]);
    s
}

/// A boundary surface `Strip`, the last feature, from the edge of `body` at `pick` to the curve
/// `draw` makes in a sketch at `height`.
fn strip(s: &mut Session, body: &str, pick: [f64; 3], height: &str, draw: impl FnOnce(&mut Session) -> Value) {
    run(s, "sketch.create", json!({"plane": "XY", "offset": height, "name": "Over"}));
    let made = draw(s);
    run(s, "sketch.finish", json!({}));
    let over = made["created"]["curves"].clone();
    let u = json!([{"body": body, "edges": [pick]}, {"sketch": "Over", "curves": over}]);
    run(s, "surface.boundary", json!({"u": u, "body_name": "Strip"}));
    assert_eq!(said_last(s), "");
}

fn said_last(s: &mut Session) -> String {
    let name = s.doc.features.last().unwrap().name.clone();
    said(s, &name)
}

/// The free edges of a wall between two others are its top and its foot, which no change of the
/// other walls makes trade numbers: the strip stays on the wall it was made from, silently. In the
/// channel the first wall's top comes to lie where the picked one, the third wall's, was.
#[test]
fn a_wall_between_others_keeps_its_own_edges() {
    let mut s = strip_from_walls("P", "20 mm", json!([[0, 0], ["P", 0], ["P", 30], ["2*P", 30], ["2*P", 0], [100, 0]]));
    set(&mut s, "P", "40 mm");
    assert_bounds(&mut s, "Strip", [-50.0, 0.0, 60.0, 80.0, 30.0, 300.0]);
    assert_eq!(said_last(&mut s), "");
    // Longer, then higher than long: the body's box is widest another way.
    let mut s = strip_from_walls("W", "100 mm", json!([[0, 0], [40, 0], [40, 30], ["W", 30]]));
    set(&mut s, "W", "200 mm");
    set(&mut s, "H", "210 mm");
    assert_bounds(&mut s, "Strip", [-50.0, 0.0, 210.0, 40.0, 30.0, 300.0]);
    assert_eq!(said_last(&mut s), "");
    let mut s = strip_from_walls("N", "40 mm", json!([[0, 0], ["N", 0], ["N", 30], [100, 30]]));
    set(&mut s, "N", "60 mm");
    set(&mut s, "H", "110 mm");
    assert_bounds(&mut s, "Strip", [-50.0, 0.0, 110.0, 60.0, 30.0, 300.0]);
    assert_eq!(said_last(&mut s), "");
}

/// The edge of a hole of radius 5 in a 100 by 60 plate, its middle at (30, Y). At Y = 45 the plate's
/// straight foot is nearer the old pick (12 mm) than the hole is, but no hole.
#[test]
fn a_round_edge_is_not_taken_for_a_straight_one() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "Y", "expression": "12 mm"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], [100, 0], [100, 60], [0, 60]], "closed": true}));
    run(&mut s, "sketch.circle.center", json!({"center": [30, "Y"], "radius": 5}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "profiles": [0], "body_name": "Plate"}));
    strip(&mut s, "Plate", [35.0, 12.0, 0.0], "40 mm", |s| run(s, "sketch.circle.center", json!({"center": [30, 12], "radius": 5})));
    set(&mut s, "Y", "45 mm");
    let [_, _, low, _, far, high] = bounds(&mut s, "Strip");
    assert!(low.abs() < 1e-6 && (far - 50.0).abs() < 1e-6 && (high - 40.0).abs() < 1e-6, "from the hole at y = 45: {low} {far} {high}");
    assert_eq!(said_last(&mut s), "");
}

/// The upright sheet drawn at angle A keeps its edges' numbers, whichever way its box is widest.
/// Turned by 60 degrees nothing runs as the picked edge did, so its rank says nothing. Then made higher
/// than wide, the right-hand edge has the top edge's number: 10 mm past (50, 86.60) along the foot,
/// at (55, 95.26).
#[test]
fn a_turned_sheet_says_nothing_until_the_number_moves() {
    let mut s = Session::default();
    for (name, value) in [("A", "0 deg"), ("H", "60 mm")] {
        run(&mut s, "parameters.add", json!({"name": name, "expression": value}));
    }
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Foot"}));
    let made = run(&mut s, "sketch.line", json!({"points": [[0, 0], ["100 mm*cos(A)", "100 mm*sin(A)"]]}));
    run(&mut s, "sketch.finish", json!({}));
    let curves = made["created"]["curves"].clone();
    run(&mut s, "surface.extrude", json!({"sketch": "Foot", "curves": curves, "distance": "H", "body_name": "Sheet"}));
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[50, 0, 60]], "distance": "10 mm"}));
    let (half, rise) = (0.5, 0.75_f64.sqrt());
    for (angle, along, across) in [("30 deg", rise, half), ("90 deg", 0.0, 1.0), ("60 deg", half, rise)] {
        set(&mut s, "A", angle);
        assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0 * along, 100.0 * across, 70.0]);
        assert_eq!(said(&mut s, "Extend1"), "", "{angle}");
    }
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 110.0 * half, 110.0 * rise, 140.0]);
    assert!(said(&mut s, "Extend1").contains("[50, 0, 60] (now the edge through"));
}

/// A flat sheet W by D (100 by 60) with a corner at the origin, turned about that by A, its far side
/// (y = D) extended by 10 mm.
fn flat_extended() -> Session {
    let mut s = Session::default();
    for (name, value) in [("A", "0 deg"), ("W", "100 mm"), ("D", "60 mm")] {
        run(&mut s, "parameters.add", json!({"name": name, "expression": value}));
    }
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    let corners = json!([[0, 0], ["W*cos(A)", "W*sin(A)"], ["W*cos(A) - D*sin(A)", "W*sin(A) + D*cos(A)"], ["-D*sin(A)", "D*cos(A)"]]);
    run(&mut s, "sketch.line", json!({"points": corners, "closed": true}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[50, 60, 0]], "distance": "10 mm"}));
    s
}

/// The box of the rectangle from `low` to `high` turned by `angle` degrees about the origin.
fn turned_box(angle: f64, low: [f64; 2], high: [f64; 2]) -> [f64; 6] {
    let (sin, cos) = cad_geom::det::sin_cos(angle.to_radians());
    let corners = [[low[0], low[1]], [high[0], low[1]], [high[0], high[1]], [low[0], high[1]]].map(|[x, y]| [x * cos - y * sin, x * sin + y * cos]);
    let least = |k: usize| corners.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min);
    let most = |k: usize| corners.iter().map(|c| c[k]).fold(f64::NEG_INFINITY, f64::max);
    [least(0), least(1), 0.0, most(0), most(1), 0.0]
}

/// Turned, a flat sheet's other sides run as the picked one did, or more nearly so than it does. Which of
/// them it was tells nothing then: the number is used, and as the sheet may have another by it, said.
/// The number is right but at 90 degrees, where it is the near side's, as in 0.72.0.
#[test]
fn a_flat_sheet_turned_goes_by_the_number_and_says_so() {
    let far = ([0.0, 0.0], [100.0, 70.0]);
    let near = ([0.0, -10.0], [100.0, 60.0]);
    for (angle, (low, high)) in [(60.0, far), (-60.0, far), (50.0, far), (-50.0, far), (-90.0, far), (90.0, near)] {
        let mut s = flat_extended();
        set(&mut s, "A", &format!("{angle} deg"));
        assert_bounds(&mut s, "Sheet", turned_box(angle, low, high));
        assert!(said(&mut s, "Extend1").contains("[50, 60, 0] (now the edge through"), "{angle}");
    }
    // A quarter turn, and then either size or both changed: still the far side.
    let mut s = flat_extended();
    set(&mut s, "A", "-90 deg");
    set(&mut s, "W", "120 mm");
    assert_bounds(&mut s, "Sheet", turned_box(-90.0, [0.0, 0.0], [120.0, 70.0]));
    set(&mut s, "D", "80 mm");
    assert_bounds(&mut s, "Sheet", turned_box(-90.0, [0.0, 0.0], [120.0, 90.0]));
    // 60 by 100 is what a quarter turn gives as well: by the number, the right-hand side, and said.
    let mut s = flat_extended();
    set(&mut s, "W", "60 mm");
    set(&mut s, "D", "100 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 70.0, 100.0, 0.0]);
    assert!(said(&mut s, "Extend1").contains("[50, 60, 0] (now the edge through"));
}

/// The upright sheet turned about its left-hand side: the right-hand side, extended, still runs exactly
/// as it did. At 120 degrees it is the first along x and no longer the last, while the number, along
/// y, is still right. At -60 the number is the left-hand side's, and it is the last along x still. There
/// the pick at (100, 0, 30), carried with the sheet's box, is on that side, at (50, -86.60, 30). At 60 it
/// is carried to (50, 0, 30), 50 from the left-hand side and 86.60 from this one, and the box is widest
/// along y instead of x: the right side all the same, but not beyond doubt, so it is said.
#[test]
fn an_upright_side_turned_about_another_stays_that_side() {
    for (angle, sure) in [("120 deg", false), ("-60 deg", true), ("60 deg", false)] {
        let mut s = Session::default();
        run(&mut s, "parameters.add", json!({"name": "A", "expression": "0 deg"}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Foot"}));
        let made = run(&mut s, "sketch.line", json!({"points": [[0, 0], ["100 mm*cos(A)", "100 mm*sin(A)"]]}));
        run(&mut s, "sketch.finish", json!({}));
        let curves = made["created"]["curves"].clone();
        run(&mut s, "surface.extrude", json!({"sketch": "Foot", "curves": curves, "distance": "60 mm", "body_name": "Sheet"}));
        run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[100, 0, 30]], "distance": "10 mm"}));
        set(&mut s, "A", angle);
        let degrees: f64 = angle.trim_end_matches(" deg").parse().unwrap();
        let [x0, y0, _, x1, y1, _] = turned_box(degrees, [0.0, 0.0], [110.0, 0.0]);
        assert_bounds(&mut s, "Sheet", [x0, y0, 0.0, x1, y1, 60.0]);
        assert_eq!(said(&mut s, "Extend1").is_empty(), sure, "{angle}");
    }
}

/// A flat 100 by 60 sheet with its corners cut at 45 degrees, the far side extended by 10 mm between
/// the lines of the two cuts, and D made 140. The cuts run neither with that side nor across it, so
/// they aren't counted, whatever rounding makes of 45 degrees. The area is 100 D, less four corners of
/// c² / 2, and 10 mm past a side of 100 - 2 c, less 10² / 2 at either end.
#[test]
fn sides_at_45_degrees_are_not_counted() {
    for c in [7.3, 10.0] {
        let mut s = Session::default();
        run(&mut s, "parameters.add", json!({"name": "D", "expression": "60 mm"}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
        let (across, up) = (100.0 - c, format!("D - {c} mm"));
        let corners = json!([[c, 0], [across, 0], [100, c], [100, up], [across, "D"], [c, "D"], [0, up], [0, c]]);
        run(&mut s, "sketch.line", json!({"points": corners, "closed": true}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
        run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[50, 60, 0]], "distance": "10 mm"}));
        for d in [60.0, 140.0] {
            set(&mut s, "D", &format!("{d} mm"));
            assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, d + 10.0, 0.0]);
            let area = run(&mut s, "inspect.measure", json!({}))["total"]["area_mm2"].as_f64().unwrap_or(f64::NAN);
            let want = 100.0 * d - 2.0 * c * c + 10.0 * (100.0 - 2.0 * c) - 100.0;
            assert!((area - want).abs() < 1e-6, "{c}, {d}: {area}, not {want}");
            assert_eq!(said(&mut s, "Extend1"), "", "{c}, {d}");
        }
    }
}

/// The far side of a sheet drawn about the origin, which grows both ways; and the floor of a slot 40
/// wide and 50 deep in the far side of a sheet W by 90, extended by 10 mm into the slot. Narrowed from
/// 200 to 130 the sheet has the middle of its near side pass the slot's: 130 * 90 - 40 * 50 + 10 * 40.
#[test]
fn a_centred_sheet_and_the_floor_of_a_slot_keep_their_sides() {
    let extended = |name: &str, value: &str, corners: Value, pick: [f64; 3]| {
        let mut s = Session::default();
        run(&mut s, "parameters.add", json!({"name": name, "expression": value}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
        run(&mut s, "sketch.line", json!({"points": corners, "closed": true}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
        run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [pick], "distance": "10 mm"}));
        s
    };
    let mut s = extended("D", "60 mm", json!([[-50, "-D/2"], [50, "-D/2"], [50, "D/2"], [-50, "D/2"]]), [0.0, 30.0, 0.0]);
    set(&mut s, "D", "140 mm");
    assert_bounds(&mut s, "Sheet", [-50.0, -70.0, 0.0, 50.0, 80.0, 0.0]);
    assert_eq!(said(&mut s, "Extend1"), "");
    let slot = json!([[0, 0], ["W", 0], ["W", 90], [100, 90], [100, 40], [60, 40], [60, 90], [0, 90]]);
    let mut s = extended("W", "200 mm", slot, [80.0, 40.0, 0.0]);
    set(&mut s, "W", "130 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 130.0, 90.0, 0.0]);
    let area = run(&mut s, "inspect.measure", json!({}))["total"]["area_mm2"].as_f64().unwrap_or(f64::NAN);
    assert!((area - 10100.0).abs() < 1e-6, "{area}");
    assert_eq!(said(&mut s, "Extend1"), "");
}

/// Moved up and made higher than wide, the sheet has neither end nor the middle of its box where it was
/// along z, and nothing tells that from a half turn: the number is used, as before, and said.
#[test]
fn a_side_of_a_sheet_both_moved_and_resized_goes_by_the_number() {
    let mut s = extended();
    set(&mut s, "z0", "20 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 20.0, 100.0, 0.0, 90.0]);
    assert_eq!(said(&mut s, "Extend1"), "");
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 20.0, 110.0, 0.0, 160.0]);
    assert!(said(&mut s, "Extend1").contains("[50, 0, 60] (now the edge through"));
}

/// A flat 100 by 60 sheet, its far side extended, and then a notch of 20 by 20 cut before that from the
/// corner at the origin. Three sides run as the far side does and not two, so which of two it was tells
/// nothing. By the number, the third of six by x, it is the notch's upright side, as before, and said:
/// 100 * 60 - 20 * 20 + 10 * 20.
#[test]
fn a_side_added_that_runs_as_the_picked_one_leaves_the_number() {
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], [100, 0], [100, 60], [0, 60]], "closed": true}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Corner"}));
    run(&mut s, "sketch.line", json!({"points": [[20, -5], [20, 20], [-5, 20]]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.trim", json!({"body": "Sheet", "curves": {"sketch": "Corner"}, "keep": [50, 30, 0], "name": "Notch"}));
    run(&mut s, "timeline.suppress", json!({"feature": "Notch", "suppressed": true}));
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[50, 60, 0]], "distance": "10 mm"}));
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 70.0, 0.0]);
    run(&mut s, "timeline.suppress", json!({"feature": "Notch", "suppressed": false}));
    let area = run(&mut s, "inspect.measure", json!({}))["total"]["area_mm2"].as_f64().unwrap_or(f64::NAN);
    assert!((area - 5800.0).abs() < 1e-6, "{area}");
    assert_bounds(&mut s, "Sheet", [0.0, 0.0, 0.0, 100.0, 60.0, 0.0]);
    assert!(said_last(&mut s).contains("[50, 60, 0] (now the edge through"));
}

/// In a part moved by (200, 30, 0) the picked side is followed as well, in the part's own frame.
#[test]
fn a_side_picked_in_a_moved_part_stays_that_side() {
    let mut s = Session::default();
    run(&mut s, "component.create", json!({"name": "Part", "grounded": false, "activate": true}));
    upright(&mut s);
    run(&mut s, "occurrence.move", json!({"occurrence": "Part:1", "translate": [200, 30, 0]}));
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[250, 30, 60]], "distance": "10 mm"}));
    for h in [60.0, 140.0] {
        set(&mut s, "H", &format!("{h} mm"));
        assert_bounds(&mut s, "Sheet", [200.0, 30.0, 0.0, 300.0, 30.0, h + 10.0]);
        assert_eq!(said_last(&mut s), "", "{h}");
    }
}

/// A name given another number by hand, in a saved design or a script, is that edge's: the first by x
/// is the left-hand edge.
#[test]
fn a_number_changed_by_hand_is_the_one_used() {
    let mut s = saved_and_opened(&extended(), |doc| {
        let extend = doc["features"].as_array_mut().unwrap().iter_mut().find(|f| f["name"] == "Extend1").unwrap();
        let name = extend["edge_names"][0].as_str().and_then(|name| name.strip_suffix("~3")).unwrap().to_string();
        extend["edge_names"][0] = json!(format!("{name}~1"));
    });
    assert_bounds(&mut s, "Sheet", [-10.0, 0.0, 0.0, 100.0, 0.0, 60.0]);
}

/// The top edge of a flat 100 by 60 sheet, one end lowered by 10: it no longer runs quite as it did
/// and the pick is off it, while the foot still runs so. It is the edge picked all the same.
/// 100 (60 + 50) / 2 and 10 mm past an edge of sqrt(100² + 10²).
#[test]
fn an_edge_with_one_end_lowered_is_still_the_picked_one() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "K", "expression": "60 mm"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], [100, 0], [100, "K"], [0, 60]], "closed": true}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": [[50, 60, 0]], "distance": "10 mm"}));
    set(&mut s, "K", "50 mm");
    let area = run(&mut s, "inspect.measure", json!({}))["total"]["area_mm2"].as_f64().unwrap_or(f64::NAN);
    assert!((area - 5500.0 - 10.0 * 10100.0_f64.sqrt()).abs() < 1e-6, "{area}");
    assert_eq!(said(&mut s, "Extend1"), "");
}

/// 0.72.0 names an edge picked again and leaves the place of the one before, without its rank. A
/// pick outside its place's box, or places that aren't one a name, are not judged by.
#[test]
fn a_place_left_from_an_earlier_pick_is_not_used() {
    let mut s = extended();
    let old = s.doc.features.iter().find(|f| f.name == "Extend1").unwrap().edge_refs.clone();
    set(&mut s, "H", "140 mm");
    run(&mut s, "timeline.edit", json!({"feature": "Extend1", "set": {"edges": [[50, 0, 140]]}}));
    let mut place = serde_json::to_value(&old[0]).unwrap();
    assert_eq!(place.as_object_mut().unwrap().remove("rank"), Some(json!({"along": "z", "before": 1, "of": 2, "number": 3})));
    for places in [vec![place.clone()], vec![place.clone(), place]] {
        let mut left = saved_and_opened(&s, |doc| {
            let extend = doc["features"].as_array_mut().unwrap().iter_mut().find(|f| f["name"] == "Extend1").unwrap();
            extend["edge_refs"] = Value::Array(places.clone());
        });
        set(&mut left, "H", "150 mm");
        assert_bounds(&mut left, "Sheet", [0.0, 0.0, 0.0, 100.0, 0.0, 160.0]);
        assert_eq!(said(&mut left, "Extend1"), "");
    }
}

/// All four edges of the sheet, each extended by 10 mm. Higher than wide they trade numbers, but
/// they are still all its edges.
#[test]
fn all_the_edges_of_a_sheet_stay_all_its_edges() {
    let mut s = Session::default();
    upright(&mut s);
    let rim = json!([[50, 0, 60], [100, 0, 30], [50, 0, 0], [0, 0, 30]]);
    run(&mut s, "surface.extend", json!({"body": "Sheet", "edges": rim, "distance": "10 mm"}));
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Sheet", [-10.0, 0.0, -10.0, 110.0, 0.0, 150.0]);
    assert_eq!(said_last(&mut s), "");
}

const TOP: &str = "may be on a different edge than was picked: [50, 0, 60]; check it, or pick it again";

/// How many names the last feature keeps, and how many of its places.
fn kept(s: &Session) -> (usize, usize) {
    let f = s.doc.features.last().unwrap();
    (f.edge_names.iter().filter(|n| !n.is_empty()).count(), f.edge_refs.iter().filter(|r| r.is_kept()).count())
}

/// A strip 10 mm wide square to the upright sheet, along its top edge.
fn ruled() -> Session {
    let mut s = Session::default();
    upright(&mut s);
    run(&mut s, "surface.ruled", json!({"body": "Sheet", "edges": [[50, 0, 60]], "distance": "10 mm", "body_name": "Strip"}));
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    s
}

/// A ruled surface takes the edge nearest the point. While that is the edge picked it says nothing,
/// also where the edge's number went to another. Moved up by its own height, the sheet's foot is at
/// the pick and is taken, as before, and the ruled surface says so.
#[test]
fn a_ruled_surface_from_another_edge_says_so() {
    for (name, value, want) in [
        ("z0", "3 mm", [0.0, -10.0, 63.0, 100.0, 0.0, 63.0]),
        ("H", "63 mm", [0.0, -10.0, 63.0, 100.0, 0.0, 63.0]),
        ("W", "200 mm", [0.0, -10.0, 60.0, 200.0, 0.0, 60.0]),
        ("W", "58 mm", [0.0, -10.0, 60.0, 58.0, 0.0, 60.0]),
    ] {
        let mut s = ruled();
        set(&mut s, name, value);
        assert_bounds(&mut s, "Strip", want);
        assert_eq!(said_last(&mut s), "", "{name} = {value}");
    }
    let mut s = ruled();
    set(&mut s, "z0", "60 mm");
    assert_bounds(&mut s, "Strip", [0.0, -10.0, 60.0, 100.0, 0.0, 60.0]);
    assert_eq!(said_last(&mut s), TOP);
    let mut again = saved_and_opened(&s, |_| {});
    set(&mut again, "W", "120 mm");
    assert_eq!(said_last(&mut again), TOP);
    // Narrowed past the pick, the right-hand edge is the nearest.
    let mut s = ruled();
    set(&mut s, "W", "48 mm");
    assert_bounds(&mut s, "Strip", [48.0, -10.0, 0.0, 48.0, 0.0, 60.0]);
    assert!(said_last(&mut s).contains("[50, 0, 60] (now the edge through [48, 0, 30])"));
}

/// An edit of the ruled surface keeps the edge's name and place, and with them the warning; the edge
/// picked again, at the same point, is the one there now. A design saved without them builds the
/// same and says nothing.
#[test]
fn a_ruled_surface_keeps_its_edge_until_it_is_picked_again() {
    let mut s = ruled();
    set(&mut s, "z0", "60 mm");
    let mut old = saved_and_opened(&s, |doc| {
        let strip = doc["features"].as_array_mut().unwrap().last_mut().unwrap().as_object_mut().unwrap();
        strip.remove("edge_names");
        strip.remove("edge_refs");
    });
    set(&mut old, "W", "120 mm");
    assert_bounds(&mut old, "Strip", [0.0, -10.0, 60.0, 120.0, 0.0, 60.0]);
    assert_eq!((said_last(&mut old), kept(&old)), (String::new(), (0, 0)));
    let feature = s.doc.features.last().unwrap().name.clone();
    run(&mut s, "timeline.edit", json!({"feature": feature, "set": {"distance": "5 mm"}}));
    assert_eq!(said_last(&mut s), TOP);
    run(&mut s, "timeline.edit", json!({"feature": feature, "set": {"edges": [[50, 0, 60]]}}));
    assert_bounds(&mut s, "Strip", [0.0, -5.0, 60.0, 100.0, 0.0, 60.0]);
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    // Now the foot is the edge picked: back down, the top edge is at the pick.
    set(&mut s, "z0", "0 mm");
    assert_eq!(said_last(&mut s), TOP);
}

/// An edit that sends the picks again as they were, 3 mm below the edge since that moved, keeps the
/// name and the place, so a later change is still judged by them.
#[test]
fn a_pick_sent_again_off_its_edge_keeps_its_name() {
    let mut s = ruled();
    set(&mut s, "z0", "3 mm");
    let feature = s.doc.features.last().unwrap().name.clone();
    run(&mut s, "timeline.edit", json!({"feature": feature, "set": {"edges": [[50, 0, 60]], "distance": "5 mm"}}));
    assert_bounds(&mut s, "Strip", [0.0, -5.0, 63.0, 100.0, 0.0, 63.0]);
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    set(&mut s, "z0", "60 mm");
    assert_eq!(said_last(&mut s), TOP);
}

/// A flat sheet, `W` wide (100) and 60 deep, with a riser at x = 40 from y = 30 to 60.
fn stepped() -> Session {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "W", "expression": "100 mm"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], ["W", 0], ["W", 30], [40, 30], [40, 60], [0, 60]], "closed": true}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "body_name": "Sheet"}));
    s
}

/// Narrowed to 45 the sheet's edges are numbered the other way and the riser's number is the left
/// edge's. The ruled surface doesn't follow the number: it stays on the riser, and says nothing.
#[test]
fn a_number_that_moved_says_nothing_where_the_point_is_still_on_the_edge() {
    let mut s = stepped();
    run(&mut s, "surface.ruled", json!({"body": "Sheet", "edges": [[40, 45, 0]], "distance": "10 mm", "body_name": "Strip"}));
    for w in ["45 mm", "200 mm"] {
        set(&mut s, "W", w);
        assert_bounds(&mut s, "Strip", [40.0, 30.0, 0.0, 40.0, 60.0, 10.0]);
        assert_eq!(said_last(&mut s), "", "W = {w}");
    }
}

/// A blend from the upright sheet's top edge to the foot of another 40 high above it, at z1 (200).
/// Each of its two chains is judged on its own sheet.
#[test]
fn a_blend_from_another_edge_says_so_at_either_end() {
    let build = || {
        let mut s = Session::default();
        upright(&mut s);
        run(&mut s, "parameters.add", json!({"name": "z1", "expression": "200 mm"}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "offset": "z1", "name": "Upper"}));
        let made = run(&mut s, "sketch.line", json!({"points": [[0, 30], [100, 30]]}));
        run(&mut s, "sketch.finish", json!({}));
        let curves = made["created"]["curves"].clone();
        run(&mut s, "surface.extrude", json!({"sketch": "Upper", "curves": curves, "distance": "40 mm", "body_name": "Over"}));
        let (from, to) = (json!({"body": "Sheet", "edges": [[50, 0, 60]]}), json!({"body": "Over", "edges": [[50, 30, 200]]}));
        run(&mut s, "surface.blend", json!({"from": from, "to": to, "body_name": "Strip"}));
        assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (2, 2)));
        s
    };
    let mut s = build();
    set(&mut s, "z0", "3 mm");
    set(&mut s, "z1", "203 mm");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 63.0, 100.0, 30.0, 203.0]);
    assert_eq!(said_last(&mut s), "");
    let mut s = build();
    set(&mut s, "z0", "60 mm");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 60.0, 100.0, 30.0, 200.0]);
    assert_eq!(said_last(&mut s), TOP);
    // The upper sheet lowered by its height: its top edge is at the pick.
    let mut s = build();
    set(&mut s, "z1", "160 mm");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 60.0, 100.0, 30.0, 200.0]);
    assert_eq!(said_last(&mut s), TOP.replace("[50, 0, 60]", "[50, 30, 200]"));
    // The edge of one end picked again: the other keeps what it has.
    let feature = s.doc.features.last().unwrap().name.clone();
    run(&mut s, "timeline.edit", json!({"feature": feature, "set": {"to": {"body": "Over", "edges": [[50, 30, 200]]}}}));
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (2, 2)));
    set(&mut s, "z0", "60 mm");
    assert_eq!(said_last(&mut s), TOP);
}

/// A flat sheet from y = 130 on matched to the far edge, y = y0 + 60, of another 60 deep. That one
/// moved by its depth has its near edge at the pick.
#[test]
fn a_match_to_another_edge_says_so() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "y0", "expression": "0 mm"}));
    for (name, near, far) in [("Low", json!("y0"), json!("y0 + 60 mm")), ("Strip", json!(130), json!(180))] {
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": format!("{name} outline")}));
        run(&mut s, "sketch.line", json!({"points": [[0, near], [100, near], [100, far], [0, far]], "closed": true}));
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.patch", json!({"sketch": format!("{name} outline"), "body_name": name}));
    }
    run(&mut s, "surface.match", json!({"body": "Strip", "faces": [[50, 150, 0]], "target": "Low", "edges": [[50, 60, 0]], "order": "g1"}));
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    let near = |s: &mut Session| bounds(s, "Strip")[1];
    set(&mut s, "y0", "3 mm");
    assert!((near(&mut s) - 63.0).abs() < 1e-3);
    assert_eq!(said_last(&mut s), "");
    set(&mut s, "y0", "60 mm");
    assert!((near(&mut s) - 60.0).abs() < 1e-3);
    assert_eq!(said_last(&mut s), TOP.replace("[50, 0, 60]", "[50, 60, 0]"));
}

/// Walls 60 high over a line with corners at x = P, P, 2P and 2P (20), opened along the last, at
/// (40, 0). At P = 40 the first corner is there and is opened: the first wall comes off, not the last.
#[test]
fn an_unstitch_along_another_edge_says_so() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "P", "expression": "20 mm"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Foot"}));
    let made = run(&mut s, "sketch.line", json!({"points": [[0, 0], ["P", 0], ["P", 30], ["2*P", 30], ["2*P", 0], [100, 0]]}));
    run(&mut s, "sketch.finish", json!({}));
    let curves = made["created"]["curves"].clone();
    run(&mut s, "surface.extrude", json!({"sketch": "Foot", "curves": curves, "distance": "60 mm", "body_name": "Walls"}));
    run(&mut s, "surface.unstitch", json!({"body": "Walls", "edges": [[40, 0, 30]]}));
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    // Whether the wall from x = `from` to `to` on y = 0 is a body of its own.
    let alone = |s: &mut Session, from: f64, to: f64| {
        let m = run(s, "inspect.measure", json!({}));
        let on = |b: &Value, corner: &str, want: [f64; 3]| (0..3).all(|i| (b["bbox"][corner][i].as_f64().unwrap() - want[i]).abs() < 1e-6);
        m["bodies"].as_array().unwrap().iter().any(|b| on(b, "min", [from, 0.0, 0.0]) && on(b, "max", [to, 0.0, 60.0]))
    };
    assert!(alone(&mut s, 40.0, 100.0));
    set(&mut s, "P", "21 mm");
    assert!(alone(&mut s, 42.0, 100.0));
    assert_eq!(said_last(&mut s), "");
    set(&mut s, "P", "40 mm");
    assert!(alone(&mut s, 0.0, 40.0) && !alone(&mut s, 80.0, 100.0));
    assert_eq!(said_last(&mut s), TOP.replace("[50, 0, 60]", "[40, 0, 30]"));
}

/// A 200 by 60 plate from x = x0 with holes of radius 5 and 6 at x0 + 30 and x0 + 70, and a copy of it
/// with the second filled. Moved by the holes' distance, the first hole is at the pick and is
/// filled instead. Any edge of a hole stands for the hole.
#[test]
fn an_untrim_of_another_hole_says_so() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "x0", "expression": "0 mm"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    let (x0, x1) = ("x0", "x0 + 200 mm");
    run(&mut s, "sketch.line", json!({"points": [[x0, 0], [x1, 0], [x1, 60], [x0, 60]], "closed": true}));
    run(&mut s, "sketch.circle.center", json!({"center": ["x0 + 30 mm", 20], "radius": 5}));
    run(&mut s, "sketch.circle.center", json!({"center": ["x0 + 70 mm", 20], "radius": 6}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "profiles": [0], "body_name": "Plate"}));
    let face = json!({"body": "Plate", "point": [150, 50, 0]});
    run(&mut s, "surface.untrim", json!({"face": face, "holes": [[76, 20, 0]], "body_name": "Copy"}));
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    let left_open = |s: &mut Session| {
        let m = run(s, "inspect.measure", json!({}));
        let copy = m["bodies"].as_array().unwrap().iter().find(|b| b["name"] == "Copy").unwrap();
        ((12000.0 - copy["area_mm2"].as_f64().unwrap()) / std::f64::consts::PI).round()
    };
    set(&mut s, "x0", "3 mm");
    assert_eq!((left_open(&mut s), said_last(&mut s)), (25.0, String::new()));
    set(&mut s, "x0", "40 mm");
    assert_eq!(left_open(&mut s), 36.0);
    let said = said_last(&mut s);
    assert!(said.starts_with("may be on a different edge than was picked: [76, 20, 0] (now the edge through ["), "{said}");
}

/// A pipe along the sheet's top edge follows it wherever the sheet goes. By the name alone, higher
/// than wide the number is the right-hand edge's: the pipe runs along that, as before, and says
/// so. Without the place it says nothing.
#[test]
fn a_pipe_follows_its_edge() {
    let mut s = Session::default();
    upright(&mut s);
    let path = json!({"path_body": "Sheet", "path_edges": [[50, 0, 60]], "diameter": 2, "operation": "new", "body_name": "Rail"});
    run(&mut s, "solid.pipe", path);
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    for (w, h, z0) in [(100.0, 60.0, 60.0), (200.0, 60.0, 0.0), (100.0, 99.0, 0.0)] {
        for (name, value) in [("H", 20.0), ("W", w), ("H", h), ("z0", z0)] {
            set(&mut s, name, &format!("{value} mm"));
        }
        assert_bounds(&mut s, "Rail", [0.0, -1.0, z0 + h - 1.0, w, 1.0, z0 + h + 1.0]);
        assert_eq!(said_last(&mut s), "", "{w} by {h} at {z0}");
    }
    let mut old = saved_and_opened(&s, |doc| {
        doc["features"].as_array_mut().unwrap().last_mut().unwrap().as_object_mut().unwrap().remove("edge_refs");
    });
    let by_number = unranked(&s);
    set(&mut s, "H", "140 mm");
    assert_bounds(&mut s, "Rail", [0.0, -1.0, 139.0, 100.0, 1.0, 141.0]);
    assert_eq!(said_last(&mut s), "");
    let mut s = by_number;
    for (s, want) in [(&mut old, ""), (&mut s, FLIPPED)] {
        set(s, "H", "140 mm");
        assert_bounds(s, "Rail", [99.0, -1.0, 0.0, 101.0, 1.0, 140.0]);
        assert_eq!(said_last(s), want);
    }
    let feature = s.doc.features.last().unwrap().name.clone();
    run(&mut s, "timeline.edit", json!({"feature": feature, "set": {"path_edges": [[50, 0, 140]]}}));
    assert_bounds(&mut s, "Rail", [0.0, -1.0, 139.0, 100.0, 1.0, 141.0]);
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
}

/// A circle swept along the riser, 30 long, of the flat sheet with a step, as a solid and as a
/// surface. Narrowed to 45 mm it is along the riser still; by the number it is along the left edge,
/// 60 long.
#[test]
fn a_sweep_follows_its_edge() {
    for (command, operation) in [("solid.sweep", json!({"operation": "new"})), ("surface.sweep", json!({}))] {
        let mut s = stepped();
        run(&mut s, "sketch.create", json!({"plane": "XZ", "name": "Ring"}));
        run(&mut s, "sketch.circle.center", json!({"center": [40, 0], "radius": 2}));
        run(&mut s, "sketch.finish", json!({}));
        let mut sweep = json!({"sketch": "Ring", "path_body": "Sheet", "path_edges": [[40, 45, 0]], "body_name": "Rail"});
        for (key, value) in operation.as_object().unwrap() {
            sweep[key] = value.clone();
        }
        run(&mut s, command, sweep);
        assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)), "{command}");
        set(&mut s, "W", "200 mm");
        assert_bounds(&mut s, "Rail", [38.0, 0.0, -2.0, 42.0, 30.0, 2.0]);
        assert_eq!(said_last(&mut s), "", "{command}");
        let old = unranked(&s);
        set(&mut s, "W", "45 mm");
        assert_bounds(&mut s, "Rail", [38.0, 0.0, -2.0, 42.0, 30.0, 2.0]);
        assert_eq!(said_last(&mut s), "", "{command}");
        let mut s = old;
        set(&mut s, "W", "45 mm");
        assert_bounds(&mut s, "Rail", [38.0, 0.0, -2.0, 42.0, 60.0, 2.0]);
        assert_eq!(
            said_last(&mut s),
            "may be on a different edge than was picked: [40, 45, 0] (now the edge through [0, 30, 0]); check it, or pick it again",
            "{command}"
        );
    }
}

/// A plate W long and 60 deep with holes of radius 5 at y = 30 and these x, and a strip from the hole
/// at `at`, picked at `pick`, to a circle at z = 40.
fn strip_from_hole(long: &str, holes: &[f64], at: f64, pick: [f64; 3]) -> Session {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "W", "expression": long}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], ["W", 0], ["W", 60], [0, 60]], "closed": true}));
    for x in holes {
        run(&mut s, "sketch.circle.center", json!({"center": [x, 30], "radius": 5}));
    }
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "profiles": [0], "body_name": "Plate"}));
    strip(&mut s, "Plate", pick, "40 mm", |s| run(s, "sketch.circle.center", json!({"center": [at, 30], "radius": 5})));
    s
}

/// A hole is often picked just where its edge starts and ends, which is no corner: the pick is on that
/// hole. Holes at 30 and 70: made longer, the plate would carry the pick to the second, but the
/// strip is still on the first, and says nothing. Holes at 120 to 180: in a plate 400 long the strip is
/// on the one at 140, the second of four, still. The number of that one, the fifth edge by x, is
/// then the one at 180's, which is used where there is only the number, as before, and said.
#[test]
fn a_pick_where_a_hole_starts_is_on_that_hole() {
    for pick in [[35.0, 30.0, 0.0], [30.0, 35.0, 0.0]] {
        let mut s = strip_from_hole("100 mm", &[30.0, 70.0], 30.0, pick);
        set(&mut s, "W", "200 mm");
        let [near, _, _, far, _, _] = bounds(&mut s, "Strip");
        assert!((near - 25.0).abs() < 1e-3 && (far - 35.0).abs() < 1e-3, "{near} to {far}");
        assert_eq!(said_last(&mut s), "", "{pick:?}");
    }
    for (pick, text) in [([145.0, 30.0, 0.0], "[145, 30, 0]"), ([140.0, 35.0, 0.0], "[140, 35, 0]")] {
        let mut s = strip_from_hole("200 mm", &[120.0, 140.0, 160.0, 180.0], 140.0, pick);
        let old = unranked(&s);
        set(&mut s, "W", "400 mm");
        assert!((bounds(&mut s, "Strip")[3] - 145.0).abs() < 1e-3);
        assert_eq!(said_last(&mut s), "", "{pick:?}");
        let mut s = old;
        set(&mut s, "W", "400 mm");
        assert!((bounds(&mut s, "Strip")[3] - 185.0).abs() < 1e-3);
        let said = said_last(&mut s);
        assert!(said.starts_with(&format!("may be on a different edge than was picked: {text} (now the edge through [")), "{said}");
    }
}

/// Holes of radius 5 in a plate 100 by 200, one of them at x = X, and a strip from another. The plate is
/// longest along y, so moving the one along x leaves the numbers, and the strip, though the two have
/// changed places along x: past the other (40 to 80, beside 60), or out of line with it (30 to 31).
#[test]
fn a_hole_moved_past_the_picked_one_leaves_it_picked() {
    for (from, to, centres, at) in [
        ("40 mm", "80 mm", json!([["X", 50], [60, 60]]), [60.0, 60.0]),
        ("30 mm", "31 mm", json!([["X", 90], [30, 110], [70, 90], [70, 110]]), [30.0, 110.0]),
    ] {
        let mut s = Session::default();
        run(&mut s, "parameters.add", json!({"name": "X", "expression": from}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
        run(&mut s, "sketch.line", json!({"points": [[0, 0], [100, 0], [100, 200], [0, 200]], "closed": true}));
        for centre in centres.as_array().unwrap() {
            run(&mut s, "sketch.circle.center", json!({"center": centre, "radius": 5}));
        }
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.patch", json!({"sketch": "Outline", "profiles": [0], "body_name": "Plate"}));
        let [x, y] = at;
        strip(&mut s, "Plate", [x + 5.0, y, 0.0], "40 mm", |s| run(s, "sketch.circle.center", json!({"center": at, "radius": 5})));
        set(&mut s, "X", to);
        let got = bounds(&mut s, "Strip");
        let want = [x - 5.0, y - 5.0, 0.0, x + 5.0, y + 5.0, 40.0];
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-3), "{got:?}, not {want:?}");
        assert_eq!(said_last(&mut s), "", "{to}");
    }
}

/// A box `L` long (100), 30 deep and 40 high, with a slot 10 wide in its top at x = 70, from y = `Y`
/// (10) back. At Y = -5 it cuts the box's front top edge in two.
fn slotted_box() -> Session {
    let mut s = Session::default();
    for (name, value) in [("L", "100 mm"), ("Y", "10 mm")] {
        run(&mut s, "parameters.add", json!({"name": name, "expression": value}));
    }
    run(&mut s, "solid.box", json!({"corner": [0, 0, 0], "length": "L", "width": 30, "height": 40, "body_name": "Box"}));
    run(&mut s, "solid.box", json!({"corner": [70, "Y", 35], "length": 10, "width": 15, "height": 10, "operation": "cut"}));
    s
}

/// The name of an edge cut in two finds neither piece, and the edge at the pick is used. That is a piece
/// of the edge picked, whatever became of the box: nothing to say.
#[test]
fn a_piece_of_the_picked_edge_is_not_another_edge() {
    let mut s = slotted_box();
    strip(&mut s, "Box", [20.0, 0.0, 40.0], "200 mm", |s| run(s, "sketch.line", json!({"points": [[0, 0], [60, 0]]})));
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 40.0, 100.0, 0.0, 200.0]);
    set(&mut s, "Y", "-5 mm");
    set(&mut s, "L", "120 mm");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 40.0, 70.0, 0.0, 200.0]);
    assert_eq!(said_last(&mut s), "");
}

/// A hole that moves from the right of the middle of a plate's long edges to the left gives both the
/// next number. A ruled surface along one of them stays on it, and says nothing.
#[test]
fn a_hole_moved_across_the_plate_leaves_its_edges_picked() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "X", "expression": "60 mm"}));
    run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
    run(&mut s, "sketch.line", json!({"points": [[0, 0], [100, 0], [100, 60], [0, 60]], "closed": true}));
    run(&mut s, "sketch.circle.center", json!({"center": ["X", 30], "radius": 5}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "surface.patch", json!({"sketch": "Outline", "profiles": [0], "body_name": "Sheet"}));
    run(&mut s, "surface.ruled", json!({"body": "Sheet", "edges": [[50, 60, 0]], "distance": "10 mm", "body_name": "Strip"}));
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    set(&mut s, "X", "25 mm");
    assert_bounds(&mut s, "Strip", [0.0, 60.0, 0.0, 100.0, 60.0, 10.0]);
    assert_eq!(said_last(&mut s), "");
}

/// A plate made longer than its holes reach numbers them anew: the number of the picked hole is
/// another's. An untrim goes by the point, which is still on the hole picked, just where its edge
/// starts and ends: that one is filled (told by its radius), and nothing is said.
#[test]
fn a_plate_made_longer_leaves_its_holes_picked() {
    for (pick, filled) in [([125.0, 30.0, 0.0], 5.0_f64), ([146.0, 30.0, 0.0], 6.0)] {
        let mut s = Session::default();
        run(&mut s, "parameters.add", json!({"name": "W", "expression": "200 mm"}));
        run(&mut s, "sketch.create", json!({"plane": "XY", "name": "Outline"}));
        run(&mut s, "sketch.line", json!({"points": [[0, 0], ["W", 0], ["W", 60], [0, 60]], "closed": true}));
        for (x, r) in [(120, 5), (140, 6), (160, 7), (180, 8)] {
            run(&mut s, "sketch.circle.center", json!({"center": [x, 30], "radius": r}));
        }
        run(&mut s, "sketch.finish", json!({}));
        run(&mut s, "surface.patch", json!({"sketch": "Outline", "profiles": [0], "body_name": "Plate"}));
        let face = json!({"body": "Plate", "point": [10, 10, 0]});
        run(&mut s, "surface.untrim", json!({"face": face, "holes": [pick], "body_name": "Copy"}));
        assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
        set(&mut s, "W", "400 mm");
        let m = run(&mut s, "inspect.measure", json!({}));
        let copy = m["bodies"].as_array().unwrap().iter().find(|b| b["name"] == "Copy").unwrap();
        let open = (24000.0 - copy["area_mm2"].as_f64().unwrap()) / std::f64::consts::PI;
        assert!((open - (25.0 + 36.0 + 49.0 + 64.0 - filled * filled)).abs() < 1e-3, "{pick:?}: {open}");
        assert_eq!(said_last(&mut s), "", "{pick:?}");
    }
}

/// A ruled surface along the front top edge of a box, cut in two since, stays on the piece at the
/// pick, whatever became of the box.
#[test]
fn a_ruled_surface_on_a_piece_of_the_picked_edge_says_nothing() {
    let mut s = slotted_box();
    run(&mut s, "surface.ruled", json!({"body": "Box", "edges": [[20, 0, 40]], "distance": "10 mm", "body_name": "Strip"}));
    assert_eq!((said_last(&mut s), kept(&s)), (String::new(), (1, 1)));
    set(&mut s, "Y", "-5 mm");
    set(&mut s, "L", "120 mm");
    assert_bounds(&mut s, "Strip", [0.0, 0.0, 40.0, 70.0, 0.0, 50.0]);
    assert_eq!(said_last(&mut s), "");
}

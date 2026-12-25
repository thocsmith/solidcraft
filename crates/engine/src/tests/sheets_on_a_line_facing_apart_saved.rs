//! Sheets of different heights stitched at one line, in a design saved by 0.72.0, which left their
//! faces facing different ways.

use super::*;

/// Whether the one body's faces face different ways, as Thicken finds; its 4 sheets of 30 by 20, 14,
/// 24 and 11 and 8 of 30 by 10 have 30 · 69 + 8 · 300 = 4470 mm².
#[track_caller]
fn faces_apart(s: &mut Session, when: &str) -> bool {
    let m = run(s, "inspect.measure", json!({}));
    assert_eq!(m["body_count"], 1, "{when}: {m}");
    let b = &m["bodies"][0];
    let kernel = &b["kernel"];
    // On the line 6 edges between 5 vertices, then 3 edges and 2 vertices for each sheet, and 4 of
    // each for each sheet apart from it.
    assert_eq!(
        (kernel["shells"].as_u64(), kernel["faces"].as_u64(), kernel["edges"].as_u64(), kernel["vertices"].as_u64()),
        (Some(9), Some(12), Some(6 + 12 + 32), Some(5 + 8 + 32)),
        "{when}: {b}"
    );
    assert!(rel(b["area_mm2"].as_f64().unwrap(), 4470.0) < 1e-9, "{when}: {b}");
    let state = s.model.state();
    let sheet = &state.body("Sewn").unwrap().body;
    solidcraft_kernel::thicken(sheet, 1.0, true).is_err_and(|e| e.to_string().contains("face different ways"))
}

/// Four sheets that end at different heights on a line, listed in an order in which 0.72.0 joined
/// three of them in a ring that has no one way to face. With eight sheets apart from them listed
/// after, it made the body all the same. Opened, the design is shown as saved. The rebuilt body has
/// the same shape, so nothing is said and it takes the saved one's place, its faces facing one way.
#[test]
fn sheets_on_a_line_saved_facing_apart_by_0_72_0_face_one_way_when_rebuilt() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/sheets-on-a-line-facing-apart-0.72.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    assert!(faces_apart(&mut s, "when opened"));
    let said = s.settle_recheck(true);
    assert!(said.is_empty(), "{said:?}");
    assert!(!faces_apart(&mut s, "rebuilt"));
    assert!(s.model.results.iter().all(|r| r.error.is_none()), "{:?}", s.model.results);
}

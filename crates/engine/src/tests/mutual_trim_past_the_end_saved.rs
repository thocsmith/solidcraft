use super::*;

/// The area of all the design's bodies.
fn whole_area(s: &mut Session) -> f64 {
    let m = run(s, "inspect.measure", json!({}));
    m["total"]["area_mm2"].as_f64().unwrap()
}

/// `mutual-trim-past-the-end-0.72.0.sc`, saved by SolidCraft 0.72.0 (`solidcraft-cli run --save`): #38317's
/// script. `Flat` is z = 0 over x −20…0, y −5…5, and `Curved` a B-spline sheet that comes down
/// toward it and stops at x = 5, picked first and trimmed by it with extend. 0.72.0 ended `Curved` at
/// x = 4, beyond `Flat`, and cut `Flat` by the part of the extension it had cut away, to 85.4927 mm²
/// of its 200: with `Curved` as it is, 360.496674 in all.
///
/// This build (the split family's pending result version, `split-mutual-trim-past-the-end.txt`)
/// extends both to x = 4. `Curved` ends where it did; `Flat` is 24 × 10. Opened, the design is shown
/// as saved; the rebuild says it came out differently, and Undo shows the trim as it is now.
#[test]
fn a_mutual_trim_cut_past_the_end_saved_by_0_72_0_is_joined_when_opened() {
    let (saved, saved_flat) = (360.496_674, 85.492_676);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/mutual-trim-past-the-end-0.72.0.sc");
    let mut s = Session { open_stale: Some(Box::new(|_| panic!("nothing view-only is shown"))), ..Session::default() };
    run(&mut s, "doc.open", json!({"path": path}));
    assert!(rel(whole_area(&mut s), saved) < 1e-6, "shown as saved: {} against {saved}", whole_area(&mut s));
    let said = s.settle_recheck(true).join(" ");
    assert!(said.contains("came out differently"), "{said}");
    run(&mut s, "edit.undo", json!({}));
    let joined = saved - saved_flat + 240.0;
    assert!(rel(whole_area(&mut s), joined) < 1e-6, "the rebuild: {} against {joined}", whole_area(&mut s));
}

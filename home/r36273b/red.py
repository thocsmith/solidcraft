"""red.py: takes the fix out in steps by edits, runs the tests, puts the file back. Passes only when
every named test ran and failed (a build error is no failure of a test)."""
import subprocess, sys
F = "crates/kernel-solidcore/src/surface_extend.rs"
KT = "cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- surface_extend::"
SPLIT = ("    let at = split_seams(&piece, faces);\n    if at.is_empty() {", "    let at = split_seams(&piece, faces);\n    if at.len() < usize::MAX {")
# the rule before: every two faces (a face with itself too) share as many edges as they did
COUNT = ("    Ok(match not_as_before(body, &out, &alone)? {", """    let _ = not_as_before(body, &out, &alone);
    let counted = |r: &brep::Brep, name: &dyn Fn(usize) -> Option<usize>| {
        let mut pairs = BTreeMap::new();
        for e in &r.edges {
            if let [a, b] = e.uses.as_slice() {
                let (x, y) = (name(a.face as usize), name(b.face as usize));
                *pairs.entry((x.min(y), x.max(y))).or_insert(0usize) += 1;
            }
        }
        pairs
    };
    let was: Vec<Option<usize>> = out.history().map(|h| h.faces.iter().map(own_face).collect()).unwrap_or_default();
    let same = counted(out.record(), &|f| was.get(f).copied().flatten()) == counted(r, &Some);
    Ok(match (!same).then_some(BoundsApart::Parted) {""")
OPEN = ("open_along_a_seam(body, out, &was, alone, tol)?.then_some(BoundsApart::LiesAlong)", "open_along_a_seam(body, out, &was, alone, tol)?.then_some(BoundsApart::LiesAlong).filter(|_| false)")
CASES = [
  ("the count of shared edges, as before", [SPLIT, COUNT], KT, [
    "faces_back_on_their_bounds_one_after_the_other_are_sewn_all_along", "a_face_goes_back_beside_one_never_trimmed", "three_spans_go_back_in_every_order",
    "three_faces_round_a_corner_go_back_in_every_order", "a_side_that_meets_its_neighbour_again_past_a_notch_is_sewn_there",
    "a_closed_face_back_on_its_bounds_is_sewn_all_round", "a_face_that_meets_another_edge_instead_of_its_seam_is_left_apart"]),
  ("no seam made one edge", [SPLIT], KT, ["faces_back_on_their_bounds_one_after_the_other_are_sewn_all_along"]),
  ("no look at open edges on a seam", [OPEN], KT, ["a_face_that_comes_to_lie_along_another_is_left_apart"]),
  ("the count, in the app", [SPLIT, COUNT], "cargo test -p solidcraft-engine --lib --no-fail-fast -- faces_back_to_their_bounds_in_two_features",
   ["faces_back_to_their_bounds_in_two_features_are_the_sheet_they_are_in_one", "faces_back_to_their_bounds_in_two_features_saved_by_0_73_0"]),
]
was, bad = open(F).read(), False
for name, edits, command, wants in CASES:
    s = was
    for a, b in edits:
        assert s.count(a) == 1, (name, s.count(a), a)
        s = s.replace(a, b)
    try:
        open(F, "w").write(s)
        r = subprocess.run(command, shell=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    finally:
        open(F, "w").write(was)
    lines = r.stdout.splitlines()
    failed = {l.split("::")[-1].split(" ")[0] for l in lines if l.startswith("test ") and l.endswith("FAILED")}
    passed = sum(l.startswith("test ") and l.endswith(" ok") for l in lines)
    missing = [w for w in wants if w not in failed]
    print(f"== {name}: failed {sorted(failed)}, {passed} passed")
    print("\n".join(l for l in lines if l.startswith("error") or "panicked at" in l or l.startswith("  left:") or l.startswith(" right:"))[:6000])
    print("NOT RED: " + ", ".join(missing) if missing else "RED AS WANTED")
    bad = bad or bool(missing)
sys.exit(bad)

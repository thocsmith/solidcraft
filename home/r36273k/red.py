"""red.py old|new: takes the fixes out one after the other by edits, runs the tests, puts the files
back. Passes only when every named test ran and failed (a build error is no failure of a test)."""
import subprocess, sys
F = "crates/kernel-solidcore/src/surface_extend.rs"
P = "solidcore/crates/solidcore-kernel/src/intersect/curve_class/p3.rs"
KT = "cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- surface_extend::"
SPLIT = (F, "    if at.is_empty() {\n        return Ok(piece);\n    }\n    let joined = |vertices", "    if at.len() < usize::MAX {\n        return Ok(piece);\n    }\n    let joined = |vertices")
# the rule before: every two faces (a face with itself too) share as many edges as they did
COUNT = (F, "    Ok(match not_as_before(body, &out, alone)? {", """    let _ = not_as_before(body, &out, alone);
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
OPEN = (F, "open_along_a_seam(body, out, &was, alone, tol)?.then_some(BoundsApart::LiesAlong)", "open_along_a_seam(body, out, &was, alone, tol)?.then_some(BoundsApart::LiesAlong).filter(|_| false)")
# an old seam held in part is enough
PART = (F, """        for e in record_edges(r, old)? {
            if !lies_on(out, new, e, tol)? {""", """        for (i, e) in old.iter().zip(record_edges(r, old)?) {
            if !lies_on(out, new, e, tol)? && !any_lies_on(body, &[*i], &record_edges(o, new)?, tol)? {""")
# a kept face is not looked at for an open side on a new seam
KEPT = (F, "theirs.retain(|(_, back)| went_back || *back);", "theirs.retain(|_| went_back);")
CORNER = (F, "        None if held_by_a_corner(r, &parts) =>", "        None if held_by_a_corner(r, &parts) && faces.is_empty() =>")
NOTE = (F, " || out.shell_count() > body.shell_count() {", " {")
# several faces the kernel fails to sew are refused in its words
RAW = (F, "    let why = match alone.and_then(", "    if faces.len() > 1 && let Ok(a) = &alone {\n        sewn_back_to_bounds(body, faces, a)?.ok();\n    }\n    let why = match alone.and_then(")
EARLY = (F, "    Ok(match not_as_before(body, &out, alone)? {", "    if held_by_a_corner(r, &parts) {\n        return Ok(Err(BoundsApart::HeldByACorner));\n    }\n    Ok(match not_as_before(body, &out, alone)? {")
STAY = (F, "was_split || vertex_near(&sheet, v, *p, tol)?;", "was_split || (vertex_near(&sheet, v, *p, tol)? && tol < 0.0);")
# the kept faces of a group in one record, though a corner alone joins them
ONE = (F, "for part in parts.iter().filter(|p| p.iter().all(|f| group.contains(f) && !alone.contains_key(f))) {",
  "for part in [group.iter().filter(|f| !alone.contains_key(*f)).copied().collect::<Vec<usize>>()].iter().filter(|p| !p.is_empty()) {")
# a closed curve only the way its start is nearer
WAY = (P, "            let reversed = !runs_reversed(k, whole, edge)?;", "            let reversed = runs_reversed(k, whole, edge)?;")
# a bent curve on its copy by the chords alone
COPY = (P, "            || (proof == Proof::ControlPoints\n", "            || (proof == Proof::ControlPoints\n                && tol < 0.0\n")
# the weights of two arcs compared as they are
WEIGHTS = (P, "/ low);\n        power *= k;\n", "/ low);\n        power *= if k > 0.0 { 1.0 } else { k };\n")
# a pair halved only, never cut at a knot
KNOTS = (P, "            Proof::Tubes => None,\n", "            _ if tol > 0.0 => None,\n            Proof::Tubes => None,\n")
# a stop of the check read as a failure
STOP = (F, "    crate::body::ops_failure(BOUNDS, e)\n", "    failed(\"bounds\", e.to_string())\n")
# a piece shorter than the tolerance taken for a loop
SHORT = (P, "        if loops || proof == Proof::Tubes {", "        if loops || proof == Proof::Tubes || tol > 0.0 {")
OLD = [
  ("the count of shared edges, as before", [SPLIT, COUNT], KT, [
    "faces_back_on_their_bounds_one_after_the_other_are_sewn_all_along", "a_face_goes_back_beside_one_never_trimmed", "three_spans_go_back_in_every_order",
    "three_faces_round_a_corner_go_back_in_every_order", "a_side_that_meets_its_neighbour_again_past_a_notch_is_sewn_there",
    "a_closed_face_back_on_its_bounds_is_sewn_all_round", "a_face_that_meets_another_edge_instead_of_its_seam_is_left_apart"]),
  ("no seam made one edge", [SPLIT], KT, ["faces_back_on_their_bounds_one_after_the_other_are_sewn_all_along"]),
  ("no look at open edges on a seam", [OPEN], KT, ["a_face_that_comes_to_lie_along_another_is_left_apart"]),
  ("the count, in the app", [SPLIT, COUNT], "cargo test -p solidcraft-engine --lib --no-fail-fast -- faces_back_to_their_bounds_in_two_features",
   ["faces_back_to_their_bounds_in_two_features_are_the_sheet_they_are_in_one", "faces_back_to_their_bounds_in_two_features_saved_by_0_73_0"]),
]
NEW = [
  ("a seam held in part, and no look at kept faces", [PART, KEPT], KT, ["a_seam_sewn_back_in_part_is_refused_however_the_walls_are_drawn"]),
  ("a seam held in part, alone", [PART], KT, ["a_seam_sewn_back_in_part_is_refused_however_the_walls_are_drawn"]),
  ("a kernel failure passed on raw", [RAW], KT, ["a_seam_sewn_back_in_part_is_refused_however_the_walls_are_drawn"]),
  ("no look at kept faces", [KEPT], KT, ["a_kept_wall_left_open_on_a_new_seam_is_seen_however_the_walls_are_drawn"]),
  ("no look at corners", [CORNER], KT, ["a_wall_held_by_corners_alone_is_not_let_go"]),
  ("a held wall comes off without a word", [NOTE], KT, ["a_wall_held_by_corners_alone_is_not_let_go"]),
  ("the corner said first", [EARLY], KT, ["a_wall_held_by_corners_alone_is_not_let_go"]),
  ("every split joined", [STAY], KT, ["a_split_the_seam_had_before_stays"]),
  ("kept faces in one record", [ONE], KT, ["a_seam_sewn_back_in_part_is_refused_however_the_walls_are_drawn"]),
  ("a closed curve one way only", [WAY], KT, ["closed_walls_go_back_sewn_round_their_rim_whichever_way_each_is_drawn"]),
  ("a closed curve one way only, in the kernel", [WAY], "cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- curve_class::p3",
   ["a_closed_curve_is_on_a_closed_edge_whichever_way_each_runs"]),
  ("a bent seam by its chords alone", [COPY], KT, ["walls_on_a_long_wave_go_back_sewn_along_it"]),
  ("a bent curve by its chords alone, in the kernel", [COPY], "cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- curve_class::p3",
   ["a_curve_that_bends_far_is_on_a_copy_of_it", "rims_of_one_circle_lie_on_each_other_wherever_they_start"]),
  ("weights not brought together, in the kernel", [WEIGHTS], "cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- curve_class::p3",
   ["rims_of_one_circle_lie_on_each_other_wherever_they_start", "two_arcs_are_no_farther_apart_than_their_control_points_say"]),
  ("no cuts at knots, in the kernel", [KNOTS], "cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- curve_class::p3",
   ["a_curve_that_bends_far_is_on_a_copy_of_it"]),
  ("a stop taken for a failure", [STOP], KT, ["work_out_of_fuel_going_back_to_the_bounds_is_stopped"]),
  ("a short piece taken for a loop, in the kernel", [SHORT], "cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- curve_class::p3",
   ["a_piece_shorter_than_the_tolerance_is_on_a_closed_edge"]),
]
CASES = {"old": OLD, "new": NEW}[sys.argv[1]]
only = [a for a in sys.argv[2:] if not a.startswith("--")]  # words of the cases to run, all without
CASES = [c for c in CASES if not only or any(w in c[0] for w in only)]
assert CASES
if "--edits" in sys.argv:  # only whether every edit still finds its place
    for name, edits, _, _ in OLD + NEW:
        for f, a, _ in edits:
            assert open(f).read().count(a) == 1, (name, open(f).read().count(a), a)
    sys.exit("edits fit")
was, bad = {f: open(f).read() for f in (F, P)}, False
for name, edits, command, wants in CASES:
    now = dict(was)
    for f, a, b in edits:
        assert now[f].count(a) == 1, (name, now[f].count(a), a)
        now[f] = now[f].replace(a, b)
    try:
        for f in {f for f, _, _ in edits}:
            open(f, "w").write(now[f])
        r = subprocess.run(command, shell=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    finally:
        for f in {f for f, _, _ in edits}:
            open(f, "w").write(was[f])
    lines = r.stdout.splitlines()
    failed = {l.split("::")[-1].split(" ")[0] for l in lines if l.startswith("test ") and l.endswith("FAILED")}
    passed = sum(l.startswith("test ") and l.endswith(" ok") for l in lines)
    missing = [w for w in wants if w not in failed]
    print(f"== {name}: failed {sorted(failed)}, {passed} passed")
    print("\n".join(l for l in lines if l.startswith("error") or "panicked at" in l or l.startswith("  left:") or l.startswith(" right:"))[:6000])
    print("NOT RED: " + ", ".join(missing) if missing else "RED AS WANTED")
    bad = bad or bool(missing)
sys.exit(bad)

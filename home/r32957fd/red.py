"""red.py CASE: takes one fix out by edits, runs its tests, puts the files back. Passes only when the
named tests ran and failed on their own assertion text."""
import subprocess, sys
K = "crates/kernel-solidcore/src/"
KT = "cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- "
ENG = "cargo test -p solidcraft-engine --lib --no-fail-fast -- a_new_offset_is_read_and_edited"
EF = "crates/engine/src/cmd/edit_face.rs"
CASES = {
  "fair": (".", [(K + "native.rs", "    solidcore_ops::surface_cvs::keep_offset_definitions(body.record(), record, edited);", "    let back = solidcore_ops::surface_cvs::keep_offset_definitions(body.record(), record, edited);"),
     (K + "native.rs", "!edited.contains(f) && record.faces.get(*f).is_some_and(solidcore_ops::surface_cvs::keeps_offset)", "back.contains(f)")],
     KT + "fair_leaves_an_untouched_offset_unchecked", ["faired Certified: Fair refused for the face it leaves alone"]),
  "edit": (".", [(K + "native.rs", "on_its_net(f)).collect()", "on_its_net(f) && f == usize::MAX).collect()")],
     KT + "an_edit_of_one_face_leaves_anothers_fitted_mark", ["and still named fitted"]),
  "stitch": (".", [(K + "surfaces.rs", "    if marks.iter().all(Vec::is_empty) {\n        return sewn;", "    if !marks.is_empty() {\n        return sewn;")],
     KT + "a_stitch_keeps_its_operands_fitted_marks", ["failed: a stitch"]),
  "reach": ("solidcore", [("solidcore/crates/solidcore-offset/src/offset/offset_executive/p1.rs", "if !reach.is_finite() {", "if reach.is_nan() {")],
     "cargo test -p solidcore-offset --lib --no-fail-fast -- a_composed_sheet_with_no_finite_reach", ["no reach is proved of it: Ok(inf)"]),
  "case": ("solidcore", [("solidcore/crates/solidcore-ops/tests/kernel_cases.rs", "    \"offset_sheet_defined\",\n    \"offset_sheet_joined\",\n", "    \"offset_sheet_joined\",\n")],
     "cargo test -p solidcore-ops --test kernel_cases -- a_defined_offset_replays", ["PORTED.contains"]),
  "ask": (".", [(EF, "        _ => Ok(()),\n    }\n}\n\n/// What an edit", "        Ok(net) if net.offset && !freeform => Err(bad(cmd, \"the face keeps its offset (not_spline)\")),\n        _ => Ok(()),\n    }\n}\n\n/// What an edit")],
     ENG, ["past the choice, to the net's size: "]),
  "eval": (".", [("crates/doc/src/eval_edit_face.rs", "    let net = kernel::nets::edit_net(", "    if !freeform && kernel::nets::face_net(&mb.body, fi, usize::MAX).is_ok_and(|net| net.offset) {\n        return Err(DocError::Invalid(\"kept as an offset\".into()));\n    }\n    let net = kernel::nets::edit_net(")],
     ENG, ["taken without Convert to freeform"]),
  "words": (".", [("crates/engine/src/schema/net_edits.rs", "the sheet is a plain spline on the net as given, and does not follow the offset", "the sheet is that net, a plain spline within its bound of the offset")],
     ENG, ["no bound is claimed for it"]),
}
where, edits, command, wants = CASES[sys.argv[1]]
was = {}
try:
    for path, a, b in edits:
        s = open(path).read()
        was.setdefault(path, s)
        assert s.count(a) == 1, (path, s.count(a), a)
        open(path, "w").write(s.replace(a, b))
    r = subprocess.run(command, shell=True, cwd=where, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
finally:
    for path, s in was.items():
        open(path, "w").write(s)
print(r.stdout[-6000:])
red = r.returncode != 0 and "test result: FAILED" in r.stdout and all(w in r.stdout for w in wants)
print("RED AS WANTED" if red else "NOT RED AS WANTED")
sys.exit(not red)

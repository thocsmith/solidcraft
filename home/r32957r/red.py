"""red.py CASE: takes one fix out by edits, runs its test, puts the files back. Passes only when the
named test ran and failed on its own assertion text."""
import subprocess, sys
T = "cargo test -p %s --lib --no-fail-fast -- %s"
EVAL = "crates/doc/src/eval.rs"
AFFINE = "solidcore/crates/cad-geom/src/affine.rs"
CASES = {
  "face": ([(EVAL, "if let Some((seen, nets)) = as_the_release_had_it {", "if let Some((seen, nets)) = as_the_release_had_it.filter(|_| false) {")],
           T % ("solidcraft-engine", "a_cut_0_75_0_saved_goes_by_each_offset_face_it_cuts_by"), ["offset_definition_saved.rs"]),
  "source": ([(EVAL, "    if src.offset_tool_as_reached {\n        return built_as_saved", "    if src.id != u64::MAX {\n        return built_as_saved")],
           T % ("solidcraft-engine", "a_mirror_of_saved_and_new_extrudes_takes_the_face_as_each_does"), ["left: [false, true, true]"]),
  "net": ([("solidcore/crates/solidcore-offset/src/offset/offset_executive/p1.rs", "            cut = within(&cut, dir, [lo, hi])?;",
            "            let _ = (within(&cut, dir, [lo, hi])?, dir);\n            let (u, v) = (base.u_knots(), base.v_knots());\n            cut = crate::nurbs::srf_tool::p1::extract_patch(&cut, crate::nurbs::geom::Rectangle { ul: u[0], ur: u[u.len() - 1], vb: v[0], vt: v[v.len() - 1] })?;")],
           "cd solidcore && " + T % ("solidcore-offset", "a_net_is_cut_beside_a_knot_at_its_own_parameters"), ["at (0.000000005, "]),
  "stretch": ([(AFFINE, "images.map(|image| image.map(|c| c / size))", "images"), (AFFINE, "(1.0 + 8.0 * f64::EPSILON) * size;", "(1.0 + 8.0 * f64::EPSILON);")],
           "cd solidcore && " + T % ("cad-geom", "a_very_small_or_large_scale_stretches_by_its_own_size"), ["[1e-310, 1e-310, 1e-310]: "]),
  "fair": ([("crates/kernel-solidcore/src/fair.rs", "Some(offset) if report.steps == 0 => *face = offset,", "Some(_) if report.steps == usize::MAX => {}")],
           T % ("solidcraft-kernel-solidcore", "fair_that_takes_no_step_leaves_a_kept_offset_its_definition"), ["the definition goes"]),
}
edits, command, wants = CASES[sys.argv[1]]
was = {}
try:
    for path, a, b in edits:
        s = open(path).read()
        was.setdefault(path, s)
        assert s.count(a) == 1, (path, s.count(a), a)
        open(path, "w").write(s.replace(a, b))
    r = subprocess.run(command, shell=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
finally:
    for path, s in was.items():
        open(path, "w").write(s)
print(r.stdout[-6000:])
red = r.returncode != 0 and "test result: FAILED" in r.stdout and all(w in r.stdout for w in wants)
print("RED AS WANTED" if red else "NOT RED AS WANTED")
sys.exit(not red)

"""red.py CASE: takes one fix out by edits, runs its test, puts the files back. Passes only when the
named test ran and failed on its own assertion text."""
import subprocess, sys
K = "crates/kernel-solidcore/src/"
KT = "cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- "
MOVE = KT + "a_moved_fitted_face_keeps_its_mark_and_its_bound_moves_with_it"
COPY = KT + "a_copy_of_a_bodys_faces_keeps_its_fitted_marks"
CASES = {
  "move": ([(K + "ops.rs", "let fitted = moved_fitted(&placed, body, &m);", "let _ = moved_fitted(&placed, body, &m);\n    let fitted = placed.fitted_faces();")], MOVE, ["a mirror, alone: one fitted face: []"]),
  "scale": ([(K + "ops.rs", "(f, tol * stretch)", "(f, tol * stretch.min(1.0))")], MOVE, ["a scale of 2, alone: "]),
  "closed": ([(K + "surfaces.rs", ".with_fitted_faces(self.fitted_faces())", "")], COPY, ["as a closed surface"]),
  "join": ([(K + "ops.rs", ".with_fitted_faces(fitted).with_face_sources(mapped)", ".with_face_sources(mapped)")], COPY, ["failed: joined"]),
  "pieces": ([(K + "body.rs", "crate::rigor::fitted_from(&history, &[self])", "Vec::new()")], COPY, ["one fitted face a piece: []"]),
  "heal": ([(K + "tolerance_heal.rs", ".with_fitted_faces(fitted)", ".with_fitted_faces({ let _: Vec<(usize, f64)> = fitted; Vec::new() })")], KT + "remap_history_for_gap_repair_preserves_stitched_face_and_edge_history", ["left: []"]),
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

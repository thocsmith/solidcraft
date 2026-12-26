"""red.py NAME: takes one fix back, runs the tests that must then fail, and puts the file back. Exit 0 = every one failed by its own assertion."""
import re, subprocess, sys
KSC = ["cargo", "test", "-p", "solidcraft-kernel-solidcore", "--lib", "--no-fail-fast", "--"]
SCK = ["cargo", "test", "-p", "solidcore-kernel", "--lib", "--no-fail-fast", "--"]
ENG = ["cargo", "test", "-p", "solidcraft-engine", "--test", "integration", "--no-fail-fast", "--"]
S = "solidcore/crates/solidcore-kernel/src/curve/straight_offset.rs"
O = "crates/kernel-solidcore/src/offset_curve.rs"
CUT = "a_straight_offset_is_cut_where_its_own_points_leave_the_face"
REDS = {
    "probe": (O, [("let loose = if self.straight() { tolerance } else { distance };", "let loose = distance; let _ = tolerance;"),
                  ("s.side, loose, self.ops_measure())", "s.side, loose, solidcore_ops::curve::OffsetMeasure::Surface)")], [(KSC, ".", [CUT])]),
    "guess": (S, [("    let (q, face) = polish(faces,", "    if shot.off.is_some() {\n        return Err(leaves());\n    }\n    let (q, face) = polish(faces,")],
              [(KSC, ".", [CUT, "a_straight_offset_across_a_smooth_edge_is_cut_where_its_own_points_leave"]), (SCK, "solidcore", ["a_station_is_on_the_face_where_the_geodesic_to_it_leaves"])]),
    "side": (S, [("settled && (next.inside || faces.go_on(face, &next, near)?)", "settled && (true || faces.go_on(face, &next, near)?)")],
             [(SCK, "solidcore", ["a_point_within_the_settling_past_the_side_is_off_the_face"])]),
    "polish": (S, [("    let (q, face) = polish(faces, p, tangent, distance, settle, &shot, past)?;", "    polish(faces, p, tangent, distance, settle, &shot, past)?;\n    let (q, face) = (shot.end, shot.face);")],
               [(KSC, ".", ["a_straight_offset_on_a_spline_face_is_square_and_as_far"]), (SCK, "solidcore", ["a_spline_face_curved_both_ways_offsets_square_and_as_far"])]),
    "reach": ("crates/doc/src/project.rs", [("measured, *across_smooth_edges)", "measured, true)")],
              [(ENG, ".", ["an_offset_curve_saved_by_0_72_0_stays_cut_when_a_parameter_drives_it", "offset_curves_on_a_parameter_run_on_or_stop_by_either_measure"])]),
}
path, edits, runs = REDS[sys.argv[1]]
was = open(path).read(); s = was
for a, b in edits:
    assert s.count(a) == 1, (s.count(a), a)
    s = s.replace(a, b)
open(path, "w").write(s); bad = 0
try:
    for cmd, cwd, tests in runs:
        r = subprocess.run(cmd + tests, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT).stdout
        print(r[-7000:])
        for t in tests:
            ok = re.search(rf"^test \S*{t} \.\.\. FAILED", r, re.M)
            print("red" if ok else "NOT RED", t); bad |= not ok
finally: open(path, "w").write(was)
sys.exit(bad)

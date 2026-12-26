"""Puts the behaviour before the last fixes back, one place each, and checks that each new test fails there. In the repo's root."""
import subprocess, sys
K = "solidcore/crates/solidcore-kernel/src/"
UI = "crates/ui-egui/src/i18n.rs"
PAST = "                    1 => tr!(locale, \"diagnostic.side_past_one\", body = &body, base = &base, at = at),\n"
back = [
    (K+"curve/proximity.rs", "|| k.check_cancelled(OP),\n                        ))?", "|| Ok(()),\n                        ))?"),
    (K+"nurbs/crv_deviation.rs", "refined.decompose_bez_with_poll(&poll)?", "refined.decompose_bez()?"),
    (K+"nurbs/crv_deviation.rs", "            poll()?;\n            piece.elevate_degree(raise)", "            piece.elevate_degree(raise)"),
    (K+"query/api_queries.rs", "*slot = FaceDistance::NotMeasured;", "*slot = FaceDistance::Beyond;"),
    (UI, "Some((stitch_result_open(locale, one)?, more", "Some((stitch_result_open(locale, one).unwrap_or_else(|| one.to_string()), more"),
    (UI, PAST, ""),
    (K+"query/overhangs.rs", "if sides.may_end_a_joint(at) && !gap_ends", "if sides.at.len() == usize::MAX && sides.may_end_a_joint(at) && !gap_ends"),
]
runs = [
    (["cargo", "test", "-p", "solidcore-kernel", "--lib", "--no-fail-fast", "--", "proximity", "crv_deviation", "open_slots", "api_queries"], "solidcore",
     ["a_stop_during_the_splines_bound_ends_the_overlap", "a_stop_during_the_hausdorff_bound_is_its_error",
      "a_face_out_of_reach_is_told_from_one_not_measured", "a_gap_under_a_face_that_was_not_measured_is_not_told"]),
    (["cargo", "test", "-p", "solidcraft-ui-egui", "--lib", "--no-fail-fast", "--", "i18n"], ".",
     ["stitch_open_edges_diagnostic_preserves_names_counts_and_other_warnings", "a_face_left_apart_at_a_shared_edge_is_said_in_the_interface_language",
      "a_side_that_runs_on_past_another_is_said_in_the_interface_language"]),
    (["cargo", "test", "-p", "solidcore-ops", "--test", "ops", "--no-fail-fast", "--", "stitch"], "solidcore", ["the_edges_that_run_on_past_a_joint_are_listed"]),
    (["cargo", "test", "-p", "solidcraft-engine", "--lib", "--no-fail-fast", "--", "cmd::surface::"], ".",
     ["a_trim_names_a_side_that_runs_on_past_the_base", "a_trim_of_crossing_sheets_names_the_wider_one", "a_list_trim_names_each_side_that_runs_on_past_the_base",
      "a_trim_names_a_side_above_a_lower_sheet_and_past_a_round_base", "a_trim_onto_the_middle_of_a_sheet_stitches_as_a_stitch_after_it_does",
      "trims_past_the_base_saved_by_0_73_0_are_built_the_same_and_named"]),
]
bad = []
try:
    for path, now, was in back:
        with open(path) as f: s = f.read()
        assert s.count(now) == 1, (path, now, s.count(now))
        with open(path, "w") as f: f.write(s.replace(now, was))
    if "--patch-only" in sys.argv: sys.exit(subprocess.run(["git", "diff", "--stat"]).returncode)
    for command, where, names in runs:
        p = subprocess.run(command, cwd=where, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        lines = p.stdout.splitlines(); print("\n".join(lines[-150:]))
        failed = {l.split()[1].split("::")[-1] for l in lines if l.startswith("test ") and l.endswith("FAILED") and not l.startswith("test result")}
        print("failed there:", sorted(failed))
        bad += [n for n in names if n not in failed] + [n+" (unexpected)" for n in failed if n not in names]
finally:
    subprocess.run(["git", "checkout", "-q", "--"] + sorted({b[0] for b in back}), check=True)
print("NOT RED or unexpected:", bad or "none"); sys.exit(bool(bad))

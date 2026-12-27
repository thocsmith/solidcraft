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
    (["cargo", "test", "-p", "solidcore-ops", "--test", "ops", "--no-fail-fast", "--", "stitch"], "solidcore", ["the_edges_that_run_on_past_a_joint_are_listed", "an_outline_that_leads_round_a_sheet_is_no_opening"]),
    (["cargo", "test", "-p", "solidcraft-engine", "--lib", "--no-fail-fast", "--", "cmd::surface::"], ".",
     ["a_trim_names_a_side_that_runs_on_past_the_base", "a_trim_of_crossing_sheets_names_the_wider_one", "a_list_trim_names_each_side_that_runs_on_past_the_base", "a_folded_sheet_grown_down_at_each_end_is_named_past_the_base_at_each",
      "a_trim_names_a_side_above_a_lower_sheet_and_past_a_round_base", "a_trim_onto_the_middle_of_a_sheet_stitches_as_a_stitch_after_it_does",
      "trims_past_the_base_saved_by_0_73_0_are_built_the_same_and_named",
      "a_trim_names_a_round_wall_past_the_base_and_one_beside_a_slanted_side", "a_trim_that_leaves_no_gap_says_nothing"]),
]
# each fix of the last round on its own: the rest as the branch has it
round2 = [
    # an outline that comes to the other sheet again anywhere is an opening
    (K+"query/overhangs.rs", "if (vertex::point(brep, again)? - end).dot(h.out) > 0.0 {", "if (vertex::point(brep, again)? - end).dot(h.out) > f64::NEG_INFINITY {"),
    # a side that turns off the line runs on whether or not the other sheet's goes on along it
    (K+"query/overhangs.rs", "                if theirs_goes_on {", "                if theirs_goes_on && reach < 0.0 {"),
    # the same place: nor is such a side asked whether it comes to the other sheet again, or the first patch above
    # keeps silent about the disc's rim and hides the second (s37078d: the test of the round base stayed green)
    (K+"query/overhangs.rs", "if let Some(again) = sides.meets_again(k, brep, h, m)? {", "if let Some(again) = if turns_off { None } else { sides.meets_again(k, brep, h, m)? } {"),
    # a face that was not measured is not there
    (K+"query/overhangs.rs", "Some(FaceDistance::NotMeasured) | None => false,", "Some(FaceDistance::NotMeasured) | None => true,"),
    # gaps are looked for without Extend, and the sides along them not named
    ("crates/doc/src/eval_surface.rs", "kernel::stitch_distance(&pieces, 0.0), extend)", "kernel::stitch_distance(&pieces, 0.0), true)"),
    # what stays open takes the place of what the Trim has said before it
    ("crates/doc/src/eval_surface.rs", "chain(said_past(&left.runs_past, names)) {\n        append_warning(warning, said);", "chain(said_past(&left.runs_past, names)) {\n        *warning = Some(said);"),
]
runs2 = [
    (["cargo", "test", "-p", "solidcore-kernel", "--lib", "--no-fail-fast", "--", "overhangs"], "solidcore", ["a_face_that_was_not_measured_is_not_taken_for_absent"]),
    (["cargo", "test", "-p", "solidcore-ops", "--test", "ops", "--no-fail-fast", "--", "stitch"], "solidcore", ["an_outline_that_leads_round_a_sheet_is_no_opening"]),
    (["cargo", "test", "-p", "solidcraft-engine", "--lib", "--no-fail-fast", "--", "cmd::surface::tests::a_trim_", "cmd::surface::tests::a_folded_sheet_"], ".",
     ["a_trim_names_a_side_above_a_lower_sheet_and_past_a_round_base", "a_trim_names_a_round_wall_past_the_base_and_one_beside_a_slanted_side", "a_trim_that_leaves_no_gap_says_nothing",
      "a_folded_sheet_grown_down_at_each_end_is_named_past_the_base_at_each", "a_trim_onto_the_middle_of_a_sheet_stitches_as_a_stitch_after_it_does"]),
]
bad = []
def one(back, runs):
    try:
        for path, now, was in back:
            with open(path) as f: s = f.read()
            assert s.count(now) == 1, (path, now, s.count(now))
            with open(path, "w") as f: f.write(s.replace(now, was))
        if "--patch-only" in sys.argv: subprocess.run(["git", "diff", "--stat"]); return
        for command, where, names in runs:
            p = subprocess.run(command, cwd=where, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
            lines = p.stdout.splitlines(); print("\n".join(lines[-150:]))
            failed = {l.split()[1].split("::")[-1] for l in lines if l.startswith("test ") and l.endswith("FAILED") and not l.startswith("test result")}
            print("failed there:", sorted(failed))
            bad.extend([n for n in names if n not in failed] + [n+" (unexpected)" for n in failed if n not in names])
    finally:
        subprocess.run(["git", "checkout", "-q", "--"] + sorted({b[0] for b in back}), check=True)
one(back, runs); one(round2, runs2)
print("NOT RED or unexpected:", bad or "none"); sys.exit(bool(bad))

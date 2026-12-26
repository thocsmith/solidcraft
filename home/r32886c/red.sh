#!/bin/bash
# Each fix taken back alone: its test must fail.
ok=1
back() { # name, file, sed, cargo test arguments
  sed -i "$3" "$2"; git diff --quiet && { echo "$1: the line to take back is not there"; ok=0; return; }
  (shift 3 && cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error" ~/red.out
  grep -q "^test .*FAILED" ~/red.out && echo "$1: fails without the fix, as it must" || { echo "$1: NOT red"; ok=0; }
  git checkout -q -- crates; touch "$2"
}
t="-p solidcraft-engine --test integration --"
back level crates/engine/src/cmd/surface.rs 's/level_at.is_some() && !level_kept && /level_at.is_some() \&\& /' $t an_edit_keeps_a_level_whose_wall_no_longer_steps
back pair crates/doc/src/midsurface/steps.rs 's/ && !left_out.iter().any(|two| r.is_of(\*two))//' $t a_pair_left_out_stays_out_of_the_sheet_on_one_level
back edges crates/doc/src/midsurface/steps.rs 's/face_between(\[a0, a1\], \[b0, b1\], level_slack(matching))/face_between([a0, a1], [b0, b1], matching)/' $t a_narrow_sloped_step_is_in_the_sheet_on_one_level
back strip crates/doc/src/midsurface/steps.rs 's/undecided_area(regions, level_slack(matching))/undecided_area(regions, matching)/' $t a_narrow_sloped_step_is_in_the_sheet_on_one_level
back narrow crates/doc/src/midsurface/steps.rs 's/undecided_area(regions, level_slack(matching))/undecided_area(regions, matching)/' $t a_narrow_thickness_is_in_the_sheet
back kept crates/engine/src/cmd/surface.rs 's/if let Some((_, points)) = &was {/if let Some((_, points)) = was.as_ref().filter(|_| false) {/' $t an_edit_leaves_out_what_its_feature_left_out
back gap crates/doc/src/midsurface/steps.rs 's/\.filter(|(_, (_, to))| reached.contains(to))/.filter(|(_, (_, to))| reached.contains(to) || true)/' $t walls_with_a_gap_between_them_are_no_steps_of_one
back named crates/doc/src/midsurface/steps.rs 's/^        match why {/        sheet.stepped.between.extend(link.between.clone());\n        match why {/' $t a_thickness_left_out_between_two_is_named
back ledge crates/doc/src/midsurface/steps.rs 's/ || ledges.contains(&g)//' $t a_thickness_left_out_between_two_is_named
back square crates/doc/src/midsurface/steps.rs 's/map_err(ops_err("a face at a step"))?, level_slack(matching))/map_err(ops_err("a face at a step"))?, matching)/' $t a_low_pad_with_leaning_sides_is_connected_along_its_slopes
back window crates/ui-egui/src/dialogs_midsurface.rs 's/p\["exclude_pairs"\] = json!(unticked);//' -p solidcraft-ui-egui --lib -- a_stored_min_thickness_is_sent_with_the_command
[ $ok = 1 ]

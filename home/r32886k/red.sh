#!/bin/bash
# Each part of this round taken back alone: its test must fail.
ok=1
back() { # name, file, sed, cargo test arguments
  sed -i "$3" "$2"; git diff --quiet && { echo "$1: the line to take back is not there"; ok=0; return; }
  (shift 3 && cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error" ~/red.out
  grep -q "^test .*FAILED" ~/red.out && echo "$1: fails without it, as it must" || { echo "$1: NOT red"; ok=0; }
  git checkout -q -- crates; touch "$2"
}
s=crates/doc/src/midsurface/steps.rs; t="-p solidcraft-engine --test integration --"
back way $s 's/if rises(q, edge, first, up, matching) != Some(false) {/if edge < usize::MAX {/' $t a_tab_narrower_than_its_plate_is_connected_and_run_through
back point $s 's/sheet.corners = cut_at(&riser.corners, &ends, matching);/sheet.corners = riser.corners.to_vec();/' $t three_thicknesses_that_meet_at_a_point_are_sewn_there
back whole $s 's/if !matches!(&by, Between::Straight(runs) if runs.is_empty()) {/if i != j {/' $t a_step_that_is_not_made_leaves_the_sheets_whole
back end $s 's/^    say_open_ends(q, built, &faces, &risers, matching)?;//' $t a_step_that_ends_inside_the_wall_is_said
back sides $s 's/    let both = on_both_sides(&q, pairs, matching)?;/    let mut both = on_both_sides(\&q, pairs, matching)?; both.clear();/' $t a_wall_that_steps_on_both_sides_is_said_or_sewn
back lean crates/doc/src/midsurface.rs 's/ || p.stepped.over.contains(&g)//' $t a_tab_on_a_side_that_is_not_square_is_connected
back edit crates/engine/src/cmd/surface.rs 's/asked.is_none() || !chosen/!chosen/' $t an_edit_without_pairs_brings_back_no_thickness_left_out
back window crates/ui-egui/src/dialogs_midsurface.rs 's/map_or(sure && !left_out, /map_or(sure, /' -p solidcraft-ui-egui --lib -- a_pair_a_feature_on_one_level_was_made_without_starts_unticked
[ $ok = 1 ]

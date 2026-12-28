#!/bin/bash
# Each part of this round taken back alone: its test must fail.
ok=1
back() { # name, folder to test in, file, sed, cargo test arguments
  sed -i "$4" "$3"; git diff --quiet && { echo "$1: the line to take back is not there"; ok=0; return; }
  (cd "$2" && shift 4 && cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error|panicked|Made \{" ~/red.out
  grep -q "^test .*FAILED" ~/red.out && echo "$1: fails without it, as it must" || { echo "$1: NOT red"; ok=0; }
  git checkout -q -- crates solidcore; touch "$3"
}
s=crates/doc/src/midsurface/steps.rs; g=solidcore/crates/cad-geom/src/level_change.rs; w=crates/ui-egui/src/dialogs_midsurface.rs
back once solidcore $g 's/if !out.contains(&far) {/if far[0].is_finite() {/' -p cad-geom --lib -- a_walk_over_many_triangles_keeps_each_point_once
back hull solidcore $g '/^pub fn outlines_apart/,/^}/s/return false;/return true;/' -p cad-geom --lib -- an_outline_that_leaves_its_control_points_box
back limits . $s 's/^    if out.is_empty() {/    if out.len() < usize::MAX {/' -p solidcraft-engine --test integration --no-fail-fast -- limits_that_hide_the_thickness an_edits_smaller_limit an_edit_of_a_feature_whose_pair_is_gone
grep -cE "^test .*FAILED" ~/red.out | grep -qx 3 || { echo "limits: not all three red"; ok=0; }
back faces . $w 's/let faces = if named { None } else { faces_of(&card.points) };/let faces = if named { None } else { faces_of(\&card.points).filter(|_| false) };/' -p solidcraft-ui-egui --lib -- a_stored_pair_is_found_again_by_its_faces
back hidden . $w 's/^    o.hidden = cards.into_iter().*/    drop(cards);/' -p solidcraft-ui-egui --lib -- a_pair_that_a_limit_hid_comes_back
[ $ok = 1 ]

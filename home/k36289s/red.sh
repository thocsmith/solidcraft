#!/bin/bash
# Each fix taken back alone: its test must fail. Run from the workspace's root.
ok=1; R=solidcore/crates/solidcore-kernel/src/surface/ruled_strip.rs
back() { # name, folder, file, sed, cargo test arguments
  sed -i "$4" "$3"; git diff --quiet && { echo "$1: the line to take back is not there"; ok=0; return; }
  (cd $2; shift 4; cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error" ~/red.out
  grep -q "^test .*FAILED" ~/red.out && echo "$1: fails without the fix, as it must" || { echo "$1: NOT red"; ok=0; }
  git checkout -q -- crates solidcore; touch "$3"
}
k="-p solidcore-kernel --lib -- surface::ruled_strip"
back slow solidcore $R 's/let mut parts = vec!\[(whole, 0)\];/let long = whole.longest(); let mut parts = vec![(whole, 0)];/; s/ALONG_SINE \* part.longest()/ALONG_SINE * long/' $k::tests::a_straight_edge_with
back round solidcore $R 's/ALONG_SINE \* part.longest() + part.rounding()/ALONG_SINE * part.longest()/' $k::tests::an_edge_along
back rise solidcore $R 's/let rise = off - edge_off;/let rise = off;/' $k::tests::a_strip_that_rises
D=crates/doc/src/document.rs; s='s/(\*face, \*corners, \*direction) = (None, RuledCorners::Mitre, None);/let _ = (face, corners, direction);/'
back read . $D "$s" -p solidcraft-doc --lib -- reading_an_extension
back reopen . $D "$s" -p solidcraft-engine --lib -- an_angle_extension_made_natural
back touch . crates/kernel-solidcore/src/surface_extend.rs 's/if corners_touch(a, b)? {/if false \&\& corners_touch(a, b)? {/' -p solidcraft-kernel-solidcore --lib -- law_strips_of_two_chains_that_touch
back corners . crates/engine/src/cmd/surface.rs 's/Some(_) => Err(bad(cmd, "`corners` must be mitre or round")),/Some(_) => Ok(RuledCorners::Mitre),/' -p solidcraft-engine --lib -- extend_law_off_several_chains_with_round
back window . crates/ui-egui/src/dialogs_surface.rs 's/ \&\& !keeps_reference_face(extra, items(inputs, 0))/ \&\& false \&\& !keeps_reference_face(extra, items(inputs, 0))/' -p solidcraft-ui-egui --lib -- the_extend_window_drops_a_reference_face
[ $ok = 1 ]

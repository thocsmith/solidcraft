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
[ $ok = 1 ]

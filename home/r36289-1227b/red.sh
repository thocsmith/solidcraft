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
back round solidcore $R 's/ALONG_SINE \* part.longest() + part.rounding()/ALONG_SINE * part.longest()/' $k::tests::an_edge_along
[ $ok = 1 ]

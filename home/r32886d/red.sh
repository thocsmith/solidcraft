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
back narrow crates/doc/src/midsurface/steps.rs 's/undecided_area(regions, level_slack(matching))/undecided_area(regions, matching)/' $t a_narrow_thickness_is_in_the_sheet
back square crates/doc/src/midsurface/steps.rs 's/map_err(ops_err("a face at a step"))?, level_slack(matching))/map_err(ops_err("a face at a step"))?, matching)/; s/foot, level_slack(matching))?/foot, matching)?/; s/top, level_slack(matching))?/top, matching)?/' $t a_low_pad_with_leaning_sides_is_connected_along_its_slopes
[ $ok = 1 ]

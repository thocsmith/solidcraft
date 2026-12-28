#!/bin/bash
# The fix taken back must fail its test. red.patch puts a switch round it (RED=edges takes it back).
t=cmd::surface::tests::extend_edit_takes_the_edges_of_another_sheet_in_the_same_place_as_new_picks
git apply ~/red.patch || exit 1
run() { timeout 7200 cargo test --no-fail-fast -p solidcraft-engine --lib -- --exact $t > ~/red.out 2>&1; grep -E "^test $t|panicked at" -A3 ~/red.out | cut -c1-400 | head; }
unset RED; run; grep -qE "^test $t \.\.\. ok" ~/red.out; in=$?
export RED=edges; run; grep -qE "^test $t \.\.\. FAILED" ~/red.out; out=$?; unset RED
git apply -R ~/red.patch || exit 1
echo "with the fix it passes: $in, without it fails: $out (0 is yes)"
[ $in = 0 ] && [ $out = 0 ]

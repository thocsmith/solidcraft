#!/bin/bash
# Each fix taken back alone: its tests must fail. red.patch puts a switch round each fix (RED=name in the environment takes
# one back; without it every fix is in), so that the crates are built once.
S=cmd::surface::tests:: F=pick_distances::face_tests::
sheet=${S}offset_edit_takes_the_faces_of_another_sheet_in_the_same_place_as_new_picks
said=${S}offset_distances_are_kept_or_said_to_be_dropped_by_timeline_add
names=${F}distances_given_on_their_own_get_their_names_back_or_are_dropped_before_the_step_goes_in
zero=${F}distances_that_read_otherwise_in_new_units_are_dropped_with_a_warning
sewn=surface_offset::tests::faces_moved_to_different_sides_within_the_tolerance_are_sewn_saying_so
good=0; rounds=4
app() { timeout 7200 cargo test --no-fail-fast -p solidcraft-doc -p solidcraft-engine -p solidcraft-kernel-solidcore --lib -- --exact "$@" > ~/red.out 2>&1; }
green() {
  local n; unset RED; app "$@"; grep -E "^test .* \.\.\. " ~/red.out
  n=$(grep -cE "^test .* \.\.\. ok$" ~/red.out); echo "with every fix in: $n of $# pass"
  [ "$n" = $# ] || { grep -E "^error" -A8 ~/red.out | head -60; tail -60 ~/red.out; [ "$n" -gt 0 ] || exit 1; }
}
red() { # fix, tests
  local fix=$1 t all=1; shift; export RED=$fix; app "$@"; unset RED
  for t in "$@"; do
    if grep -qE "^test $t \.\.\. FAILED" ~/red.out; then echo "$fix: ${t##*::} fails without the fix, as it must"
    elif grep -qE "^test $t \.\.\. ok" ~/red.out; then echo "$fix: ${t##*::} PASSES without the fix"; all=0
    else echo "$fix: ${t##*::} did not end"; all=0; fi
  done
  good=$((good + all)); grep -E "panicked at" -A3 ~/red.out | cut -c1-400 | head -30
}
git apply ~/red.patch || exit 1
green $sheet $said $names $zero $sewn
red sheet $sheet
red names $names $said
red zero $zero
red sewn $sewn
echo "$good of $rounds fail without their fix"
# (the rows after this one read the source as it was)
git apply -R ~/red.patch || exit 1
[ $good = $rounds ]

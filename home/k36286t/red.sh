#!/bin/bash
# Each fix taken back alone: its tests must fail. red.patch puts a switch round each fix (RED=name in the environment takes
# one back; without it every fix is in), so that the crates are built once.
F=pick_distances::face_tests:: X=pick_distances::extend_tests:: T=pick_distances::tests:: S=cmd::surface::tests::
units="${F}distances_that_read_otherwise_in_new_units_are_dropped_with_a_warning ${X}distances_that_read_otherwise_in_new_units_are_dropped_with_a_warning
 ${T}a_varying_thickness_that_reads_otherwise_in_new_units_is_dropped_with_a_warning"
names="${F}distances_given_on_their_own_get_their_names_back_or_are_dropped_before_the_step_goes_in
 ${X}distances_given_on_their_own_get_their_names_back_or_are_dropped_before_the_step_goes_in"
list=${S}offset_edit_with_a_list_of_equal_distances_keeps_each_picks_name
extlist=${S}extend_edit_with_a_list_of_equal_distances_keeps_each_picks_name
followed=${S}extend_distances_follow_their_edges_through_a_parameter_change
around=${S}a_varying_thickness_in_a_new_component_is_placed_in_the_active_placement
steep=thicken_taper::tests::a_taper_too_steep_across_a_turned_sheet_is_refused
good=0; rounds=7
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
green $units $names $list $extlist $followed $around $steep
red units $units
red names $names
red list $list
red extlist $extlist
red followed $followed
red around $around
red steep $steep
echo "$good of $rounds fail without their fix"
# (the rows after this one read the source as it was)
git apply -R ~/red.patch || exit 1
[ $good = $rounds ]

#!/bin/bash
# Each fix taken back alone: its tests must fail. red.patch puts a switch round nine of the fixes (RED=name in the
# environment takes one back; without it every fix is in), so that the crates are built once. order.patch takes back the
# tenth, the order of the inputs, and builds solidcraft-doc again.
D=pick_distances::face_tests:: T=pick_distances::tests:: E=cmd::surface::tests:: I=design::tests::
units="${D}distances_that_read_otherwise_in_new_units_are_dropped_with_a_warning ${D}distances_that_vary_and_read_otherwise_in_new_units_are_dropped
 ${T}a_varying_thickness_that_reads_otherwise_in_new_units_is_dropped_with_a_warning"
names="${D}the_distances_an_older_build_saved_no_names_for_get_theirs_back ${D}distances_that_vary_get_their_names_back
 ${T}the_sizes_an_older_build_saved_no_names_for_get_theirs_back"
saved="${E}distances_per_face_keep_their_size_and_name_after_0_74_0_changed_the_units ${E}varying_offset_distances_keep_their_size_and_name_after_0_74_0_changed_the_units
 ${E}varying_thicknesses_keep_their_size_and_name_after_0_74_0_changed_the_units"
sheet="${D}distances_an_older_build_took_to_another_sheet_are_dropped ${D}distances_that_vary_are_saved_with_the_sheet_they_are_on"
container="${I}a_containers_offset_distances_are_dropped_once_an_older_build_changed_the_one ${I}a_containers_varying_thickness_is_dropped_once_an_older_build_changed_the_one"
each=${E}offset_surface_takes_a_distance_per_face
cubic=frames::tests::given_picks_are_matched_to_the_saved_ones_by_point
sides=surface_offset::tests::faces_meeting_smoothly_at_different_distances_are_refused_joined_and_move_apart_apart
finite=offset::offset_executive::reach::tests::a_non_finite_offset_is_refused
order=${D}dropped_distances_leave_the_tolerance_its_name
good=0; rounds=10
app() { timeout 7200 cargo test --jobs 2 --no-fail-fast -p solidcraft-doc -p solidcraft-io -p solidcraft-engine -p solidcraft-kernel-solidcore --lib -- --exact "$@" > ~/red.out 2>&1; }
doc() { timeout 7200 cargo test --jobs 2 -p solidcraft-doc --lib -- --exact "$@" > ~/red.out 2>&1; }
sc() { timeout 7200 cargo test --jobs 2 --manifest-path solidcore/Cargo.toml -p solidcore-offset --lib -- --exact "$@" > ~/red.out 2>&1; }
green() { # how, tests
  local how=$1 n; shift; unset RED; "$how" "$@"; grep -E "^test .* \.\.\. " ~/red.out
  n=$(grep -cE "^test .* \.\.\. ok$" ~/red.out); echo "with every fix in ($how): $n of $# pass"
  [ "$n" = $# ] || { grep -E "^error" -A8 ~/red.out | head -60; tail -40 ~/red.out; exit 1; }
}
red() { # fix, how, tests
  local fix=$1 how=$2 s t all=1; s=$(date +%s); shift 2; export RED=$fix; "$how" "$@"; unset RED
  for t in "$@"; do
    if grep -qE "^test $t \.\.\. FAILED" ~/red.out; then echo "$fix: ${t##*::} fails without the fix, as it must"
    elif grep -qE "^test $t \.\.\. ok" ~/red.out; then echo "$fix: ${t##*::} PASSES without the fix"; all=0
    elif grep -qE "^error(\[|: could not compile)" ~/red.out; then echo "$fix: doesn't compile without the fix"; all=0
    elif grep -qE "^test result:.* 0 passed; 0 failed" ~/red.out; then echo "$fix: 0 tests ran for ${t##*::}"; all=0
    else echo "$fix: ${t##*::} did not end"; all=0; fi
  done
  good=$((good + all)); grep -E "^error(\[|:)|panicked at" -A3 ~/red.out | cut -c1-400 | head -30; echo "($fix: $(($(date +%s) - s)) s)"
}
git apply ~/red.patch || exit 1
green sc $finite
red finite sc $finite
rm -rf solidcore/target
green app $units $names $saved $sheet $container $each $cubic $sides $order
red units app $units $saved
red names app $names $saved
red sheet app $sheet
red container app $container
red rounding app $each
red edit app $each
red sides app $sides
red cubic app $cubic
git apply ~/order.patch || exit 1
red order doc $order
echo "$good of $rounds fail without their fix"
[ $good = $rounds ]

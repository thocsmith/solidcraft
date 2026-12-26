#!/bin/bash
# red.sh kern|ksc|cli: takes the kernel's two files back to the head before this change, then runs the tests that must fail
# (exit 0 = every one failed) or builds that CLI as ~/cli-old; puts the files back.
F="solidcore/crates/solidcore-kernel/src/curve/geodesic_offset.rs solidcore/crates/solidcore-kernel/src/curve/straight_offset.rs"
git checkout -q 5acc63173920d43793c8e4804ad7ea5000d4dd0d -- $F || exit 1
bad=0
red() { for t in "$@"; do if grep -qE "^test .*$t \.\.\. FAILED" ~/red.txt; then echo "red $t"; else echo "NOT RED $t"; bad=1; fi; done; }
case $1 in
kern) t="every_station_of_a_cones_generator a_geodesic_that_touches_the_side the_chord_search_ends_where a_straight_distance_a_cone_has_no_room"
  (cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- $t) > ~/red.txt 2>&1; tail -60 ~/red.txt
  red every_station_of_a_cones_generator_is_made_or_leaves_over_the_base a_geodesic_that_touches_the_side_stops_where_it_curves_out_over_it the_chord_search_ends_where_its_lengths_meet_though_the_chord_jumps a_straight_distance_a_cone_has_no_room_for_is_refused_in_words ;;
ksc) t="a_cones_side_line_is_offset a_straight_distance_without_room"
  cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- $t > ~/red.txt 2>&1; tail -60 ~/red.txt
  red a_cones_side_line_is_offset_up_to_the_base a_straight_distance_without_room_is_refused_in_words ;;
cli) bash ~/keep.sh cli-old || bad=1 ;;
esac
git checkout -q HEAD -- $F; exit $bad

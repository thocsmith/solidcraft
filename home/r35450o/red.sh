#!/bin/bash
# red.sh kern|ksc|fit-kern|fit-ksc|cli: takes the files of the change back, runs the tests that must fail then
# (exit 0 = every one failed) or builds that CLI as ~/cli-old; puts the files back.
# kern, ksc, cli: the kernel as it was before any of this change. fit-*: only the second part (the fit, the shorter run) taken out.
C=solidcore/crates/solidcore-kernel/src/curve
F="$C/geodesic_offset.rs $C/geodesic_across.rs $C/straight_offset.rs"; at=5acc63173920d43793c8e4804ad7ea5000d4dd0d
case $1 in fit-*) at=dfd355231bbbba61e983e1ae637323175b1b3621; F="$F crates/kernel-solidcore/src/offset_curve.rs" ;; esac
git checkout -q $at -- $F || exit 1
bad=0
red() { for t in "$@"; do if grep -qE "^test .*$t \.\.\. FAILED" ~/red.txt; then echo "red $t"; else echo "NOT RED $t"; bad=1; fi; done; }
kern() { (cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- "$@") > ~/red.txt 2>&1; tail -60 ~/red.txt; red "$@"; }
ksc() { cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- "$@" > ~/red.txt 2>&1; tail -60 ~/red.txt; red "$@"; }
case $1 in
kern) kern every_station_of_a_cones_generator_is_made_or_leaves_over_the_base a_geodesic_that_touches_the_side_stops_where_it_curves_out_over_it the_chord_search_ends_where_its_lengths_meet_though_the_chord_jumps a_straight_distance_a_cone_has_no_room_for_is_refused_in_words ;;
ksc) ksc a_cones_side_line_is_offset_up_to_the_base a_straight_distance_without_room_is_refused_in_words ;;
fit-kern) kern a_straight_offsets_fit_keeps_to_the_tolerance_between_its_readings a_geodesic_that_touches_the_side_stops_where_it_curves_out_over_it ;;
fit-ksc) ksc a_cones_side_line_is_offset_up_to_the_base a_straight_offset_at_a_large_tolerance_is_not_cut_where_its_fit_strays ;;
cli) bash ~/keep.sh cli-old || bad=1 ;;
esac
git checkout -q HEAD -- $F; exit $bad

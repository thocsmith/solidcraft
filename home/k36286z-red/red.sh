#!/bin/bash
# Each fix taken back alone: its test must fail. red.patch puts a switch round each fix (RED=name takes one
# back; without it every fix is in), so that the crates are built once.
run() { timeout 7200 cargo test --no-fail-fast -p solidcraft-engine --lib -- --exact "$@" > ~/red.out 2>&1; }
runk() { timeout 7200 cargo test --no-fail-fast -p solidcraft-kernel-solidcore --lib -- --exact "$@" > ~/red.out 2>&1; }
git apply ~/red.patch || exit 1
unset RED; bad=0
run cmd::surface::tests::extend_field_edit_gives_no_names_to_the_edges_of_another_sheet cmd::surface::tests::extend_edit_takes_the_edges_of_another_sheet_in_the_same_place_as_new_picks cmd::surface::tests::extend_distance_that_reads_another_edges_is_written_out_when_that_one_is_taken_away
grep -E "^test .* \.\.\. " ~/red.out; n=$(grep -cE "^test .* \.\.\. ok$" ~/red.out); echo "with every fix in: $n of 3 pass"
[ "$n" = 3 ] || { bad=1; tail -60 ~/red.out; }
while read -r fix t; do
  export RED=$fix; run $t; unset RED
  if grep -qE "^test $t \.\.\. FAILED" ~/red.out; then echo "$fix: fails without the fix, as it must"
  else echo "$fix: DOES NOT FAIL without the fix"; bad=1; fi
  grep -E "panicked at" -A3 ~/red.out | cut -c1-400 | head -8
done <<'L'
field cmd::surface::tests::extend_field_edit_gives_no_names_to_the_edges_of_another_sheet
edges cmd::surface::tests::extend_edit_takes_the_edges_of_another_sheet_in_the_same_place_as_new_picks
taken cmd::surface::tests::extend_distance_that_reads_another_edges_is_written_out_when_that_one_is_taken_away
L
t=surface_extend::tests::points_on_one_edge_up_to_a_spline_wall_as_wide_as_it
runk $t; grep -E "^test .* \.\.\. " ~/red.out
if grep -qE "^test $t \.\.\. ok$" ~/red.out; then echo "kernel, with every fix in: passes"; else echo "kernel, with every fix in: DOES NOT PASS"; bad=1; tail -60 ~/red.out; fi
for fix in onepick apart; do
  export RED=$fix; runk $t; unset RED
  if grep -qE "^test $t \.\.\. FAILED" ~/red.out; then echo "$fix: fails without the fix, as it must"
  else echo "$fix: DOES NOT FAIL without the fix"; bad=1; fi
  grep -E "panicked at" -A3 ~/red.out | cut -c1-400 | head -8
done
git apply -R ~/red.patch || exit 1
exit $bad

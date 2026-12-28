#!/bin/bash
# Each fix taken back alone: its test must fail. red.patch puts a switch round each fix (RED=name takes one
# back; without it every fix is in), so that the crates are built once.
run() { timeout 7200 cargo test --no-fail-fast -p solidcraft-engine --lib -- --exact "$@" > ~/red.out 2>&1; }
git apply ~/red.patch || exit 1
unset RED; bad=0
run cmd::surface::tests::offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder cmd::surface::tests::offset_field_edit_gives_no_names_to_the_faces_of_another_sheet cmd::surface::tests::offset_distances_per_face_save_the_sheet_they_are_for cmd::surface::tests::offset_surface_says_which_walls_cross_by_their_own_distances
grep -E "^test .* \.\.\. " ~/red.out; n=$(grep -cE "^test .* \.\.\. ok$" ~/red.out); echo "with every fix in: $n of 4 pass"
[ "$n" = 4 ] || { bad=1; tail -60 ~/red.out; }
while read -r fix t; do
  export RED=$fix; run $t; unset RED
  if grep -qE "^test $t \.\.\. FAILED" ~/red.out; then echo "$fix: fails without the fix, as it must"
  else echo "$fix: DOES NOT FAIL without the fix"; bad=1; fi
  grep -E "panicked at" -A3 ~/red.out | cut -c1-400 | head -8
done <<'L'
read cmd::surface::tests::offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder
sheet cmd::surface::tests::offset_field_edit_gives_no_names_to_the_faces_of_another_sheet
named cmd::surface::tests::offset_distances_per_face_save_the_sheet_they_are_for
first cmd::surface::tests::offset_surface_says_which_walls_cross_by_their_own_distances
L
git apply -R ~/red.patch || exit 1
exit $bad

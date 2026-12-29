#!/bin/bash
# Each fix taken back alone: its test must fail. red.patch puts a switch round each fix (RED=name takes one
# back; without it every fix is in), so that the crates are built once.
run() { timeout 7200 cargo test --no-fail-fast -p solidcraft-engine --lib -- --exact "$@" > ~/red35565.out 2>&1; }
git apply ~/red35565.patch || exit 1
unset RED; bad=0
run cmd::surface::tests::offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder cmd::surface::tests::offset_field_edit_gives_no_names_to_the_faces_of_another_sheet cmd::surface::tests::offset_distances_per_face_save_the_sheet_they_are_for cmd::surface::tests::offset_surface_says_which_walls_cross_by_their_own_distances cmd::surface::tests::offset_distance_that_reads_another_picks_is_written_out_when_that_one_is_taken_away
grep -E "^test .* \.\.\. " ~/red35565.out; n=$(grep -cE "^test .* \.\.\. ok$" ~/red35565.out); echo "with every fix in: $n of 5 pass"
[ "$n" = 5 ] || { bad=1; tail -60 ~/red35565.out; }
while read -r fix t; do
  export RED=$fix; run $t; unset RED
  if grep -qE "^test $t \.\.\. FAILED" ~/red35565.out; then echo "$fix: fails without the fix, as it must"
  else echo "$fix: DOES NOT FAIL without the fix"; bad=1; fi
  grep -E "panicked at" -A3 ~/red35565.out | cut -c1-400 | head -8
done <<'L'
read cmd::surface::tests::offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder
sheet cmd::surface::tests::offset_field_edit_gives_no_names_to_the_faces_of_another_sheet
named cmd::surface::tests::offset_distances_per_face_save_the_sheet_they_are_for
first cmd::surface::tests::offset_surface_says_which_walls_cross_by_their_own_distances
taken cmd::surface::tests::offset_distance_that_reads_another_picks_is_written_out_when_that_one_is_taken_away
L
git apply -R ~/red35565.patch || exit 1
# and the new test on edit.rs as it was at 890c294c5c
cat ~/edit-890c.rs > crates/engine/src/cmd/edit.rs
run cmd::surface::tests::offset_distance_that_reads_another_picks_is_written_out_when_that_one_is_taken_away
grep -E "^test .* \.\.\. " ~/red35565.out; grep -E "panicked at" -A3 ~/red35565.out | cut -c1-400 | head -8
if grep -qE "^test .* \.\.\. FAILED" ~/red35565.out && grep -q "unknown parameter" ~/red35565.out; then echo "890c294c5c: fails, as it must"; else echo "890c294c5c: DOES NOT FAIL"; bad=1; tail -30 ~/red35565.out; fi
git checkout -q -- crates/engine/src/cmd/edit.rs
exit $bad

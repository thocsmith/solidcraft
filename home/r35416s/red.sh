#!/bin/bash
# red.sh: with the fix taken back the new tests fail by their own unwraps on the refusal, and the copies stay refused.
bash ~/takeback.sh || exit 1
cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- surface_extend::tests::a_law_strip surface_extend::tests::the_check_for_a_copy 2>&1 | tee ~/red.log | tail -60
bad=0
for t in a_law_strip_straight_on_where_a_round_falls_away_is_built a_law_strip_off_a_wall_going_over_into_an_arc_is_built a_law_strip_up_a_face_that_bends_away_later the_check_for_a_copy_goes_with_the_size_and_place_of_the_body; do
  grep -q "^test .*$t ... FAILED" ~/red.log || { echo "NOT RED: $t"; bad=1; }
done
grep -q "a_law_strip_that_is_a_copy_of_a_face_is_refused_however_long ... ok" ~/red.log || { echo "copies not refused before"; bad=1; }
grep -c "would lie on a face of the body" ~/red.log
grep -q "error\[" ~/red.log && bad=1
exit $bad

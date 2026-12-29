#!/bin/bash
# Each fix taken back alone: its test must fail. red.patch puts a switch round each fix (RED=name takes one
# back; without it every fix is in), so that the crates are built once.
run() { timeout 7200 cargo test --no-fail-fast -p solidcraft-engine --lib -- --exact "$@" > ~/red41862.out 2>&1; }
git apply ~/red41862.patch || exit 1
unset RED; bad=0
run cmd::surface::tests::a_varying_offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder cmd::surface::tests::a_varying_offset_distance_that_reads_another_picks_size_keeps_it_when_that_pick_is_taken_away cmd::surface::tests::offset_distance_that_reads_another_picks_is_written_out_when_that_one_is_taken_away
grep -E "^test .* \.\.\. " ~/red41862.out; n=$(grep -cE "^test .* \.\.\. ok$" ~/red41862.out); echo "with every fix in: $n of 3 pass"
[ "$n" = 3 ] || { bad=1; tail -60 ~/red41862.out; }
while read -r fix t; do
  export RED=$fix; run $t; unset RED
  if grep -qE "^test $t \.\.\. FAILED" ~/red41862.out; then echo "$fix: fails without the fix, as it must"
  else echo "$fix: DOES NOT FAIL without the fix"; bad=1; fi
  grep -E "panicked at" -A3 ~/red41862.out | cut -c1-400 | head -8
done <<'L'
read cmd::surface::tests::a_varying_offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder
taken cmd::surface::tests::a_varying_offset_distance_that_reads_another_picks_size_keeps_it_when_that_pick_is_taken_away
taken cmd::surface::tests::offset_distance_that_reads_another_picks_is_written_out_when_that_one_is_taken_away
L
git apply -R ~/red41862.patch || exit 1
exit $bad

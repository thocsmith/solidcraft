#!/bin/bash
# Each fix taken back alone: its test must fail. red.patch puts a switch round each fix (RED=name takes one
# back; without it every fix is in), so that the crates are built once.
run() { timeout 7200 cargo test --no-fail-fast -p solidcraft-engine --lib -- --exact "$@" > ~/red.out 2>&1; }
git apply ~/red.patch || exit 1
unset RED; bad=0
run cmd::surface::tests::a_varying_offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder
grep -E "^test .* \.\.\. " ~/red.out; n=$(grep -cE "^test .* \.\.\. ok$" ~/red.out); echo "with every fix in: $n of 1 pass"
[ "$n" = 1 ] || { bad=1; tail -60 ~/red.out; }
while read -r fix t; do
  export RED=$fix; run $t; unset RED
  if grep -qE "^test $t \.\.\. FAILED" ~/red.out; then echo "$fix: fails without the fix, as it must"
  else echo "$fix: DOES NOT FAIL without the fix"; bad=1; fi
  grep -E "panicked at" -A3 ~/red.out | cut -c1-400 | head -8
done <<'L'
size cmd::surface::tests::a_varying_offset_distance_that_reads_the_first_picks_follows_it_through_a_reorder
L
git apply -R ~/red.patch || exit 1
exit $bad

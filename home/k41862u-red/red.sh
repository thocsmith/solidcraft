#!/bin/bash
# With every line as it is the test must pass; with one taken back (RED=name, red.patch puts the switches in) it must fail:
# follows: the test's old expectation, an offset made before the part moved going with it
# world: places given in the world put the offset where the sheet is shown; modelled: places given as modelled stay as they are
T=cmd::surface::tests::a_varying_offset_distance_is_read_in_the_frame_it_is_given_in
app() { timeout 7200 cargo test -p solidcraft-engine --lib -- --exact $T > ~/red.out 2>&1; }
git apply ~/red.patch || exit 1
unset RED; app
grep -qE "^test $T \.\.\. ok" ~/red.out || { echo "it does not pass as it is"; grep -E "^error|panicked at" -A8 ~/red.out | head -60; exit 1; }
echo "as it is: passes"; good=0
for r in follows world modelled; do
  export RED=$r; app; unset RED
  if grep -qE "^test $T \.\.\. FAILED" ~/red.out; then echo "$r: fails, as it must"; good=$((good + 1)); else echo "$r: does NOT fail"; fi
  grep -E "panicked at" -A3 ~/red.out | cut -c1-400 | head -4
done
git apply -R ~/red.patch || exit 1
echo "$good of 3 fail"; [ $good = 3 ]

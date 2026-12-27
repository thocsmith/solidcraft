#!/bin/bash
# The choice of an offset's base taken back (a moved face composed like a sheet offset): the kernel's test and the
# engine's two must fail. First all three must pass with it in.
P=solidcore/crates/solidcore-offset/src/offset/offset_executive/p1.rs
k=offset::offset_executive::p1::tests::a_moved_face_states_its_own_distance_and_a_sheet_offset_the_total
e1=tests::offset_definition_saved::a_face_that_keeps_its_offset_is_edited_as_0_74_0_does
e2=tests::offset_definition_saved::faces_0_74_0_moved_on_a_thicken_still_move
run() { : > ~/red.out
  (cd solidcore && cargo test -p solidcore-offset --lib -- --exact $k) >> ~/red.out 2>&1
  cargo test -p solidcraft-engine --lib -- --exact $e1 $e2 >> ~/red.out 2>&1
  grep -E "^test |^error|panicked at" -A2 ~/red.out | cut -c1-400; }
run; n=$(grep -cE "^test .* \.\.\. ok$" ~/red.out); echo "with the fix in: $n of 3 pass"
[ "$n" = 3 ] || { tail -40 ~/red.out; exit 1; }
sed -i 's/let composed = if keep_implicit {/let composed = if keep_implicit || true {/' $P
[ "$(git diff --numstat -- $P | cut -f1,2 | tr '\t' ' ')" = "1 1" ] || { echo "the edit doesn't change one line"; exit 1; }
run; n=$(grep -cE "^test .* \.\.\. FAILED$" ~/red.out); git checkout -q -- $P
echo "$n of 3 fail without the fix"; [ "$n" = 3 ]

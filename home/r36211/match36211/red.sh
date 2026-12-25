#!/bin/bash
# The new Edit Face tests must fail with the change to eval_edit_face.rs taken back; the file is put back after.
f=crates/doc/src/eval_edit_face.rs
git checkout -q upstream/main -- $f; touch $f
cargo test -p solidcraft-engine --lib -- names_a_way_on_that_works says_what_an_earlier_feature_did > red.out 2>&1
git checkout -q HEAD -- $f; touch $f
grep -E "^test |panicked|^error|test result" red.out
n=$(grep -c "^test .*FAILED" red.out); said=$(grep -c "edit the face again" red.out); rm red.out
echo "$n of the 2 new tests fail without the change; old message seen $said times"
[ "$n" = 2 ] && [ "$said" -gt 0 ]

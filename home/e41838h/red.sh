#!/bin/bash
# The three sources of 3b35631ae9 under the new tests: exactly the three named tests must fail. Exit 0 then.
P=3b35631ae9c6d01e11be608f96d47ceb31a14a08; d=crates/engine/src
f="$d/cmd/net_edits.rs $d/cmd/edit_face.rs $d/frames.rs"; o=~/red-e41838h.out
git cat-file -e $P 2>/dev/null || git fetch -q origin $P || exit 1
git checkout -q $P -- $f || exit 1; touch $f; git diff --cached --stat
cargo test -p solidcraft-engine --lib --no-fail-fast -- cmd::net_edits:: cmd::edit_face:: > $o 2>&1
git checkout -q HEAD -- $f; touch $f
grep -E "^test .*FAILED|^error|panicked|^test result" $o
for t in edit_face::tests::form_mode_draws_the_cage_on_the_placement_the_face_was_found_on edit_face::tests::form_mode_given_a_face_by_name_draws_the_cage_on_a_shown_placement net_edits::tests::a_hidden_placement_does_not_take_the_pick_of_another_one_named; do
  grep -q "^test cmd::$t ... FAILED" $o || { echo "did not fail: $t"; exit 1; }
done
grep -qE "^test result: FAILED.* 3 failed" $o

#!/bin/bash
# Each fix taken back alone: its test must fail.
ok=1
back() { # name, file, sed, directory, cargo test arguments
  sed -i "$3" "$2"; git diff --quiet && { echo "$1: the line to take back is not there"; ok=0; return; }
  (cd "$4" && shift 4 && cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error" ~/red.out
  grep -q "^test .*FAILED" ~/red.out && echo "$1: fails without the fix, as it must" || { echo "$1: NOT red"; ok=0; }
  git checkout -q -- crates solidcore; touch "$2"
}
back units crates/engine/src/cmd/edit.rs 's/entry("rounds_up_to").or_insert_with(|| stored_length(limit))/entry("rounds_up_to").or_insert_with(|| json!(limit))/' . -p solidcraft-engine --lib -- an_edit_in_inches_keeps_the_stored_radius
back formula crates/engine/src/cmd/features.rs 's/if !built_length(s, &limit).is_ok_and/if !typed_value(\&s.doc, \&limit, Kind::Length).is_ok_and/' . -p solidcraft-engine --lib -- a_formula_for_the_radius_is_checked_as_it_is_built
back shallow solidcore/crates/solidcore-blend/src/blend/find_rounds.rs 's/let past_a_quarter = .*/let past_a_quarter = true;/' solidcore -p solidcore-blend --lib -- a_round_may_turn_as_little
back shallow-part solidcore/crates/solidcore-blend/src/blend/find_rounds.rs 's/let past_a_quarter = .*/let past_a_quarter = true;/' . -p solidcraft-engine --lib -- a_round_that_turns_one_degree_comes_off
back named crates/doc/src/eval.rs 's/let at = if places.is_empty() {/let at = if true {/' . -p solidcraft-doc --lib -- every_round_left_is_named_by_its_place
[ $ok = 1 ]

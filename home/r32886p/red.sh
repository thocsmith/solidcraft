#!/bin/bash
# Each part of this round taken back alone: its test must fail.
ok=1
back() { # name, file, sed, cargo test arguments
  sed -i "$3" "$2"; git diff --quiet && { echo "$1: the line to take back is not there"; ok=0; return; }
  (shift 3 && cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error|panicked|Made \{" ~/red.out
  grep -q "^test .*FAILED" ~/red.out && echo "$1: fails without it, as it must" || { echo "$1: NOT red"; ok=0; }
  git checkout -q -- crates; touch "$2"
}
s=crates/doc/src/midsurface/steps.rs; t="-p solidcraft-engine --test integration --"
back flush $s 's/ && !another_beside(pairs, s, (under, c), &covered, matching)?/ \&\& i != j/;s/^\( *\)&& !another_beside(.*/\1\&\& i != j/' $t a_block_flush_with_the_side_of_a_pad_is_sewn_to_both
[ $ok = 1 ]

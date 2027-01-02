#!/bin/bash
# red.sh WHICH...: each fix taken back alone; its own test must fail, for its own reason.
ok=1
back() { # name, file, perl, folder, words the failure must hold, test, cargo arguments
  n=$1; f=$2; perl -0pi -e "$3" $f; git diff --quiet && { echo "$n: the line to take back is not there"; ok=0; return; }
  git diff | grep '^[-+]' | cut -c1-200
  (cd $4 && cargo test "${@:7}" -- $6) > ~/red-$n.out 2>&1; grep -E "^test |^error|panicked" -A3 ~/red-$n.out | cut -c1-400 | head -30
  if grep -q "^test .*$6.*FAILED" ~/red-$n.out && grep -qF -- "$5" ~/red-$n.out; then echo "$n: fails without the fix, as it must"; else echo "$n: NOT red"; tail -30 ~/red-$n.out | cut -c1-400; ok=0; fi
  git checkout -q -- $f; touch $f
}
O=solidcore/crates/solidcore-ops/src/surface_cvs/edit.rs
for w in "$@"; do case $w in
  insert) back insert $O 's/(knots_inserted\(face, &original, knots\)\?,\n\s*)original\.clone\(\)/$1inserted(&original, knots)?/' solidcore "nets made for a refused insertion" a_knot_insertion_past_its_budget_is_refused_before_a_net_is_made -p solidcore-ops --lib;;
  remove) back remove $O 's/(knots_removed\(face, &original, knots\)\?,\n\s*)original\.clone\(\)/$1removed(&original, knots)?/' solidcore "nets made for a refused removal" a_knot_removal_past_its_budget_is_refused_before_a_net_is_made -p solidcore-ops --lib;;
esac; done
[ $ok = 1 ]

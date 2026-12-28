#!/bin/bash
# exit 0 = with the near-a-line rule taken out, the unit test and the strip test both fail
cd "$(git rev-parse --show-toplevel)/solidcore" || exit 2
f=crates/solidcore-ops/src/sweep/common_knots.rs
grep -q 'if strip_near_a_line(&given, near) {' $f || { echo "nothing to take out"; exit 2; }
sed -i 's/if strip_near_a_line(&given, near) {/if near < 0.0 \&\& strip_near_a_line(\&given, near) {/' $f
cargo test -p solidcore-ops --lib -- a_column_near_a_line 2>&1 | tee ~/red1.log | tail -25
cargo test -p solidcore-ops --test ops -- a_strip_on_a_line_or_almost 2>&1 | tee ~/red2.log | tail -25
git checkout -- $f
grep -q 'a_column_near_a_line_keeps_its_rows ... FAILED' ~/red1.log && grep -q 'fewer_knots ... FAILED' ~/red2.log && echo "both fail without the rule"

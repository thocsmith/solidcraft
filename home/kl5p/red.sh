#!/bin/bash
# red.sh: with the rule for a farther side at the same corner switched off, the two new tests have to fail; then the tree is put back.
f=crates/kernel-solidcore/src/surface_trim.rs
[ "$(grep -c '^    if !nearest_meets {$' $f)" = 1 ] || { echo "rule not found"; exit 1; }
sed -i 's/^    if !nearest_meets {$/    if !nearest_meets \&\& reached > usize::MAX - 1 {/' $f; git diff --stat; r=0
cargo test -p solidcraft-kernel-solidcore --lib -- a_side_beside_the_other_sheet_is_not_let_go > ~/red1.txt 2>&1
cargo test -p solidcraft-engine --lib -- mutual_trim_of_three_ends_a_sheet_on_one > ~/red2.txt 2>&1
for t in 1 2; do grep -A3 'panicked at\|^test result\|^error' ~/red$t.txt; grep -q '^test result: FAILED. 0 passed; 1 failed' ~/red$t.txt || { echo "test $t did not fail"; r=1; }; done
git checkout -q -- . ; exit $r

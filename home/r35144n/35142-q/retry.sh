#!/bin/bash
# retry.sh: the removal is made once only. Both new kernel tests and the engine's test of the narrow strip must fail.
F=solidcore/crates/solidcore-kernel/src/nurbs/crv_common_knots.rs
[ "$(grep -c 'const REDUCTIONS: usize = 4;' $F)" = 1 ] || { echo "RETRY: the line to break is not there"; exit 2; }
sed -i 's/const REDUCTIONS: usize = 4;/const REDUCTIONS: usize = 1;/' $F
(cd solidcore && cargo test -p solidcore-kernel --lib -- crv_common_knots) > ~/retry.out 2>&1
cargo test -p solidcraft-engine --test integration -- a_narrow_strip_through_waves >> ~/retry.out 2>&1
git checkout -q -- $F; grep -E '^test |panicked|fewer points|^error' ~/retry.out
grep -q 'a_removal_the_certificate_does_not_prove_is_made_again_on_less ... FAILED' ~/retry.out && grep -q 'a_removal_is_made_again_four_times_at_the_most ... FAILED' ~/retry.out && grep -q 'a_narrow_strip_through_waves_on_knots_of_their_own_is_kept_between_two_of_them ... FAILED' ~/retry.out && grep -q 'has fewer points along it, 292 and 292' ~/retry.out

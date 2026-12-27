#!/bin/bash
# proof.sh: the rows are certified by the pieces' control points alone again. The new kernel test and the engine's test of the narrow strip must fail.
F=solidcore/crates/solidcore-kernel/src/nurbs/crv_common_knots.rs
[ "$(grep -c 'certified_distance_close(c, &after)' $F)" = 1 ] || { echo "PROOF: the line to break is not there"; exit 2; }
sed -i 's/certified_distance_close(c, &after)/certified_distance(c, \&after)/' $F
(cd solidcore && cargo test -p solidcore-kernel --lib -- crv_common_knots) > ~/proof.out 2>&1
cargo test -p solidcraft-engine --test integration -- a_narrow_strip_through_waves >> ~/proof.out 2>&1
git checkout -q -- $F; grep -E '^test |panicked|fewer points|^error' ~/proof.out
grep -q 'a_removal_the_control_points_alone_do_not_prove_is_proved ... FAILED' ~/proof.out && grep -q 'has fewer points along it, 292 and 292' ~/proof.out

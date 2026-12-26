#!/bin/bash
# This round's tests on the code before it: each must fail.
ok=1; t="crates/engine/tests/unit/midsurface_steps_tests.rs"; was=e515d80a669bff9b3d0c64056e74501330d5ba69
new=$(git diff $was -- $t | grep -E '^\+fn [a-z_]+\(\) \{' | sed -E 's/^\+fn ([a-z_]+).*/\1/')
git checkout -q $was -- crates/doc crates/engine/src solidcore/crates/cad-geom
cargo test -p solidcraft-engine --test integration --no-fail-fast -- midsurface_steps_tests > ~/old.out 2>&1; grep -E "^test |^error" ~/old.out
for n in $new; do [ "$n" = stepped_plate ] && continue; grep -q "$n .*FAILED" ~/old.out && echo "$n: fails on the old code, as it must" || { echo "$n: NOT red"; ok=0; }; done
grep "^test " ~/old.out | grep FAILED | awk '{print $2}' | sed 's/.*:://' | while read n; do echo "$new" | grep -qx "$n" || echo "$n: an older test fails on the old code?"; done
git checkout -q HEAD -- crates solidcore; touch crates/doc/src/lib.rs crates/doc/src/midsurface.rs crates/doc/src/midsurface/steps.rs crates/doc/src/eval_surface.rs crates/engine/src/lib.rs crates/engine/src/cmd/surface.rs crates/engine/src/schema/surface_midsurface.rs solidcore/crates/cad-geom/src/level_change.rs
git diff --quiet HEAD && [ $ok = 1 ]

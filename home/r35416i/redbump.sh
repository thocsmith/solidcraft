#!/bin/bash
# With the proof between the points read taken back, the two bump tests fail and the rest pass.
F=solidcore/crates/solidcore-kernel/src/surface/ruled_strip/face.rs
sed -i 's/    if on != Some(true) {/    if on.is_none() || on.is_some() {/' $F; git diff --quiet && exit 1
bad=0
(cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- surface::ruled_strip) > ~/rb1.log 2>&1
cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- surface_extend::tests::a_law_strip > ~/rb2.log 2>&1
grep -hE "^test .*FAILED|panicked|^error|would lie" ~/rb1.log ~/rb2.log | cut -c1-250
grep -q "a_bump_between_the_points_read_is_found ... FAILED" ~/rb1.log || bad=1
grep -q "a_law_strip_up_a_wall_with_a_bump_is_built ... FAILED" ~/rb2.log || bad=1
grep -q "a_law_strip_up_a_face_that_bends_away_later ... ok" ~/rb2.log || bad=1
git checkout -q -- solidcore; exit $bad

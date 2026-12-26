#!/bin/bash
# With the rounding of the bounds taken back, the test of the bounds fails by its own words and the rest pass.
F=solidcore/crates/solidcore-kernel/src/surface/ruled_strip/face.rs
sed -i 's/from.min(round_down(at - by))/from.min(at)/; s/to.max(round_up(at + by))/to.max(at)/; /^use .*round_down, round_up/d' $F; git diff --quiet && exit 1
bad=0
(cd solidcore && cargo test -p solidcore-kernel --lib --no-fail-fast -- surface::ruled_strip) > ~/rr.log 2>&1
grep -hE "^test |panicked|^error|not in" ~/rr.log | cut -c1-250
grep -q "the_bounds_of_a_cut_piece_hold_its_rounding ... FAILED" ~/rr.log || bad=1
grep -qE "0\.[0-9]+ not in" ~/rr.log || bad=1
git checkout -q -- solidcore; exit $bad

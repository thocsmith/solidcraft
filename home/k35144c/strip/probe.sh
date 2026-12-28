#!/bin/bash
# prints what main alone makes of one strip in two knot forms; then back to the head
cd "$(git rev-parse --show-toplevel)" || exit 2
head=$(git rev-parse HEAD); git checkout -q --detach 12d89fe16e687307106fe2d27facc7b4d3084c16 || exit 2
cat ~/strip/probe.rs >> solidcore/crates/solidcore-ops/tests/sweep.rs
(cd solidcore && cargo test -p solidcore-ops --test ops -- probe_strip_forms --nocapture 2>&1) | tee ~/probe.log | tail -20
git checkout -q -- solidcore; git checkout -q --detach "$head"; git status --short
grep -c '^PROBE\|PROBE ' ~/probe.log

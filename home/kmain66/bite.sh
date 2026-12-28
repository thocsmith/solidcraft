#!/bin/bash
# Leaves out the second try, with the longest extension that has not come round to the surface, and says which tests fail.
F=crates/kernel-solidcore/src/surface_extend.rs; cp $F /tmp/kept
python3 - $F <<'P' || exit 1
import sys
p = sys.argv[1]; s = open(p).read(); a = "longest_on.iter().chain(&longest).map("
assert s.count(a) == 1
open(p, "w").write(s.replace(a, "longest_on.iter().chain(longest.iter().filter(|_| longest_on.is_none())).map("))
P
out=$(cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- an_arc_wall 2>&1)
cp /tmp/kept $F; touch $F
grep -E '^test .*an_arc_wall|panicked|^error|test result' -A2 <<<"$out"
grep -q 'over_part_of_its_edge_stops_on_its_front \.\.\. FAILED' <<<"$out"

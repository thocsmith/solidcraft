#!/bin/bash
# labels.sh: with the closing walls of a stepped side not kept in step, the drafted rib over a slot must lose its test.
f=crates/doc/src/midsurface.rs; t=a_drafted_rib_over_a_slot_steps_onto_its_floor_and_keeps_its_round_corners
python3 - $f <<'P' || exit 1
import sys
s=open(sys.argv[1]).read(); a="                sides.splice(k + 1..k + 1, std::iter::repeat_n(from, added));\n"; assert s.count(a)==1
open(sys.argv[1],"w").write(s.replace(a,"                let _ = from;\n"))
P
cargo test -p solidcraft-doc --lib --no-fail-fast -- $t > /tmp/o 2>&1; git restore $f; touch $f
grep -E '^error|panicked|^test ' -A1 /tmp/o | cut -c1-500 | head -30
grep '^test result' /tmp/o | grep -q '0 passed; 1 failed' && echo "WITHOUT the labels: FAILS, as it must" || { echo "DOES NOT FAIL"; exit 1; }

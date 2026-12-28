#!/bin/bash
# without.sh WHAT TEST: from the repository's root, with WHAT taken out, the engine's TEST must fail.
f="solidcore/crates/solidcore-kernel/src/surface/mid_joint.rs crates/doc/src/midsurface.rs"
git restore $f && python3 ~/without.py "$1" || { echo "text not found"; git restore $f; exit 1; }
git diff --stat
cargo test -p solidcraft-engine --no-fail-fast --test integration -- "$2" --test-threads=1 > /tmp/o 2>&1
git restore $f; touch $f
grep -E '^error|^ +--> |panicked|^test |^test result' -A1 /tmp/o | cut -c1-600 | head -80
grep '^test result' /tmp/o | grep -q '0 passed; 1 failed' && echo "WITHOUT $1, $2: FAILS, as it must" || { echo "WITHOUT $1, $2: DOES NOT FAIL"; exit 1; }

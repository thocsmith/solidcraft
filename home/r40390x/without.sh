#!/bin/bash
# without.sh WHAT fails|passes TEST: the test with WHAT (rule, loop, nothing) taken out; green only if it does as said.
f=crates/kernel-solidcore/src/surface_extend.rs
git restore $f && python3 ~/without.py "$1" $f || { echo "text not found"; git restore $f; exit 1; }
git diff --stat
cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- "$3" --nocapture --test-threads=1 > /tmp/o 2>&1
git restore $f; touch $f
grep -E '^error|^  -->|^ +--> |CASE|TRIED|BUILT|REFUSED|panicked|^test |^test result' -A1 /tmp/o | cut -c1-600 | head -200
r=$(grep '^test result' /tmp/o)
case "$2" in
  fails) grep -q '0 passed; 1 failed' <<<"$r" && echo "WITHOUT $1, $3: FAILS, as it must" || { echo "WITHOUT $1, $3: DOES NOT FAIL"; exit 1; };;
  passes) grep -q ' 1 passed; 0 failed' <<<"$r" && echo "WITHOUT $1, $3: passes" || { echo "WITHOUT $1, $3: DOES NOT PASS"; exit 1; };;
esac

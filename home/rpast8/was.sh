#!/bin/bash
# was.sh REV "FILES" FILTER NAME...: runs the tests FILTER with FILES as they were at REV; each test NAME must fail there.
rev=$1; files=$2; filter=$3; shift 3
for f in $files; do git show "$rev:$f" > "$f" || exit 2; done
cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- "$filter" 2>&1 | tee ~/was.log
git checkout -q -- crates; r=0
grep -q '^test result:' ~/was.log || { echo "error: the tests did not run"; exit 3; }
for t in "$@"; do grep -qE "^test .*$t \.\.\. FAILED" ~/was.log && echo "SHOWN: $t fails without the change" || { echo "error: NOT SHOWN: $t passes without the change"; r=1; }; done
exit $r

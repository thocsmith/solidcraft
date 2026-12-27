#!/bin/bash
# bite.sh PATCH "TEST..." CARGO-ARGS...: takes a fix out of the code (PATCH) and is green only when each named test then runs and fails
p=$(readlink -f "$1"); names=$2; shift 2; here=$PWD; top=$(git rev-parse --show-toplevel)
(cd "$top" && git apply -v "$p") || exit 2
cd "$here"; cargo "$@" 2>&1 | tee ~/bite.out; bad=0
for n in $names; do if grep -qE "^test .*$n \.\.\. FAILED" ~/bite.out; then echo "fails without the fix, as it must: $n"; else echo "error: did not fail without the fix: $n"; bad=1; fi; done
(cd "$top" && git apply -R "$p") || exit 2
exit $bad

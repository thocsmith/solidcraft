#!/bin/bash
# rule.sh TEST...: with the rule out (a side extended as Surface Extend takes it, also beside the sheet), each test must fail.
f=crates/kernel-solidcore/src/surface_trim.rs
a='crate::surface_extend::extend_onto_body(x, at, &natural(self.limit()))'
[ "$(grep -cF "$a" $f)" = 1 ] || { echo "text not found"; exit 1; }
sed -i 's/crate::surface_extend::extend_onto_body(x, at, &natural(self.limit()))/crate::extend_surface(x, at, \&natural(self.limit()))/' $f
git diff --stat; bad=0
for t in "$@"; do
  cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- "$t" --nocapture --test-threads=1 > /tmp/o 2>&1
  grep -E '^error|panicked|^test |^test result' -A1 /tmp/o | cut -c1-500 | head -20
  grep '^test result' /tmp/o | grep -q '0 passed; 1 failed' && echo "WITHOUT THE RULE, $t: FAILS, as it must" || { echo "WITHOUT THE RULE, $t: DOES NOT FAIL"; bad=1; }
done
git restore $f; touch $f; exit $bad

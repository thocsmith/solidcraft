#!/bin/bash
# bite.sh: the new tests must fail with the longest joints not chosen first, and with every joint glued.
cd "$(git rev-parse --show-toplevel)/solidcore"; f=crates/solidcore-kernel/src/heal/stitch/p2.rs; bad=0
one() { # WHAT TEXT INSTEAD
  python3 - "$f" "$2" "$3" <<'P' || exit 1
import sys
s=open(sys.argv[1]).read(); assert s.count(sys.argv[2])==1
open(sys.argv[1],"w").write(s.replace(sys.argv[2],sys.argv[3]))
P
  cargo test -p solidcore-ops --test stitch --no-fail-fast -- sheets_kept_two_sided_leave > /tmp/o 2>&1
  git restore "$f"; touch "$f"
  grep -E '^error|panicked|^test ' -A1 /tmp/o | cut -c1-400 | head -12
  grep '^test result' /tmp/o | grep -q '0 passed; 1 failed' && echo "$1: FAILS, as it must" || { echo "$1: DOES NOT FAIL"; bad=1; }
}
one "without the longest first" "hanging.join_longest(k, b, self.stitch_tol_3d())?;" ""
one "every joint glued" "if hanging.turns_over(hinge) {" "if false {"
exit $bad

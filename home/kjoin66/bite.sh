#!/bin/bash
# Takes each of the two rules for the way up to a plane out of the joined function and expects its test to fail. Run from solidcore/.
F=crates/solidcore-kernel/src/eval/leaving.rs; bad=0
one() { # from, to, test
  cp $F /tmp/kept
  python3 - "$F" "$1" "$2" <<'P' || { echo "BITE $3: text not found"; bad=1; return; }
import sys
p, a, b = sys.argv[1:]
s = open(p).read()
assert s.count(a) == 1, s.count(a)
open(p, "w").write(s.replace(a, b))
P
  out=$(cargo test -p solidcore-kernel --lib --no-fail-fast -- "$3" 2>&1)
  if grep -q "$3 \.\.\. FAILED" <<<"$out"; then echo "BITE $3: fails without it"; grep -m3 -A3 panicked <<<"$out"
  else echo "BITE $3: DOES NOT FAIL"; tail -30 <<<"$out"; bad=1; fi
  cp /tmp/kept $F; touch $F
}
one 'const ROUNDING: f64 = 1e-14;' 'const ROUNDING: f64 = 1e-9;' a_meeting_is_told_by_its_distance_from_the_point_at_any_radius
one 'let bulge = bends * width * width / 8.0;' 'let bulge = 0.0 * width;' a_way_that_only_just_passes_the_plane_between_is_met
exit $bad

#!/bin/bash
# Takes each correction out again and expects exactly its test to fail. Run from solidcore/.
K=crates/solidcore-kernel/src; bad=0
one() { # file, from, to, test
  grep -qF -- "$2" "$K/$1" || { echo "BITE $4: text not found"; bad=1; return; }
  cp "$K/$1" /tmp/kept
  python3 - "$K/$1" "$2" "$3" <<'P'
import sys
p, a, b = sys.argv[1:]
s = open(p).read()
assert s.count(a) == 1, s.count(a)
open(p, "w").write(s.replace(a, b))
P
  out=$(cargo test -p solidcore-kernel --lib --no-fail-fast -- "$4" 2>&1)
  if grep -q "$4 \.\.\. FAILED" <<<"$out"; then echo "BITE $4: fails without it"; grep -m3 -A3 panicked <<<"$out"
  else echo "BITE $4: DOES NOT FAIL"; tail -30 <<<"$out"; bad=1; fi
  cp /tmp/kept "$K/$1"; touch "$K/$1"
}
one geom/datum.rs 'if !within.is_finite() {' 'if false {' the_nearest_points_within_a_reach
one nurbs/certificate/bends.rs 'err: rounded_up(2.0 * gamma(4) * length * sum + gamma(3) * off.abs()),' 'err: rounded_up(0.0),' a_circle_lost_in_the_rounding_is_refused
one topology/brep/trim_extend/ends.rs '        if asked.moved.straight {
            Ok(outward' '        if false {
            Ok(outward' a_side_straight_within_the_tolerance_ends_square_to_its_chord
one topology/brep/trim_extend/ends.rs 'const PARTINGS: u32 = 16;' 'const PARTINGS: u32 = 1;' two_curves_that_touch_half_way_to_a_crossing_still_cross
exit $bad

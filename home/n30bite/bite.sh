#!/bin/bash
# Takes each correction out again and expects exactly its test to fail. Run from the repository's root.
bad=0; root=$PWD
one() { # folder, package, file, from, to, test
  cd "$root/$1"; cp "$3" /tmp/kept
  python3 - "$3" "$4" "$5" <<'P' || { echo "BITE $6: text not found"; bad=1; return; }
import sys
p, a, b = sys.argv[1:]
s = open(p).read()
assert s.count(a) == 1, s.count(a)
open(p, "w").write(s.replace(a, b))
P
  out=$(cargo test -p "$2" --lib --no-fail-fast -- "$6" 2>&1)
  if grep -q "$6 \.\.\. FAILED" <<<"$out"; then echo "BITE $6: fails without it"; grep -m3 -A3 panicked <<<"$out"
  else echo "BITE $6: DOES NOT FAIL"; tail -30 <<<"$out"; bad=1; fi
  cp /tmp/kept "$3"; touch "$3"
}
some() { # folder, package, file, from, to, filter: at least one test of the filter fails without it
  cd "$root/$1"; cp "$3" /tmp/kept
  python3 - "$3" "$4" "$5" <<'P' || { echo "BITE $6: text not found"; bad=1; return; }
import sys
p, a, b = sys.argv[1:]
s = open(p).read()
assert s.count(a) == 1, s.count(a)
open(p, "w").write(s.replace(a, b))
P
  out=$(cargo test -p "$2" --lib --no-fail-fast -- "$6" 2>&1)
  if grep -q "\.\.\. FAILED" <<<"$out"; then echo "BITE $6: fails without it"; grep "\.\.\. FAILED\|^test result" <<<"$out"
  else echo "BITE $6: DOES NOT FAIL"; tail -30 <<<"$out"; bad=1; fi
  cp /tmp/kept "$3"; touch "$3"
}
one solidcore solidcore-kernel crates/solidcore-kernel/src/query/curve_spread.rs 'if points.windows(2).all(|pair| pair.first() == pair.last()) {' 'if points.len() < 2 {' a_chain_with_no_length_is_none
one . solidcraft-kernel-solidcore crates/kernel-solidcore/src/splitface.rs 'if !samples.iter().any(|s| cs::lies(s, on).is_some_and(|l| l.over)) {' 'if samples.is_empty() {' a_line_much_longer_than_the_edge_is_met_all_the_same
one . solidcraft-kernel-solidcore crates/kernel-solidcore/src/surface_extend/curve.rs 'let distance = s.distance + spread.within;' 'let distance = s.distance;' the_gap_told_holds_what_the_measuring_may_have_missed
one . solidcraft-doc crates/doc/src/eval_surface.rs 'at_most_mm(*distance)' 'apart_mm(*distance)' a_gap_to_a_curve_is_told_no_smaller_than_it_is
one . solidcraft-kernel-solidcore crates/kernel-solidcore/src/surface_extend.rs 'if runs_between(body, was, long, u.edge as usize, tol)? {' 'if runs_between(body, was, long, u.edge as usize, tol)? && false {' two_opposite_edges_go_up_to_one_point
some . solidcraft-kernel-solidcore crates/kernel-solidcore/src/surface_extend.rs 'apart = extension_apart(long, far, &near, &ended.values().flatten().copied().collect())?;' 'apart = extension_apart(long, far, &near, &ended.values().flatten().copied().collect())?; apart = FarPoints::default();' spline_wall_as_wide
some . solidcraft-kernel-solidcore crates/kernel-solidcore/src/surface_extend.rs 'along_far_edges(body, long, grown)?),' 'Vec::new()),' surface_extend::point::
exit $bad

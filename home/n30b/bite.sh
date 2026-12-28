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
some . solidcraft-kernel-solidcore crates/kernel-solidcore/src/surface_extend.rs 'TrimKeep::Regions(inside), Some(&apart))' 'TrimKeep::Regions(inside), None)' spline_wall
exit $bad

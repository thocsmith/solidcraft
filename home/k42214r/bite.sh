#!/bin/bash
# Takes each correction out again and expects exactly its test to fail. Run from the repository's root.
bad=0
one() { # package, file, from, to, test
  cp "$2" /tmp/kept
  python3 - "$2" "$3" "$4" <<'P' || { echo "BITE $5: text not found"; bad=1; return; }
import sys
p, a, b = sys.argv[1:]
s = open(p).read()
assert s.count(a) == 1, s.count(a)
open(p, "w").write(s.replace(a, b))
P
  out=$(cargo test -p "$1" --lib --no-fail-fast -- "$5" 2>&1)
  if grep -q "$5 \.\.\. FAILED" <<<"$out"; then echo "BITE $5: fails without it"; grep -m3 -A3 panicked <<<"$out"
  else echo "BITE $5: DOES NOT FAIL"; tail -30 <<<"$out"; bad=1; fi
  cp /tmp/kept "$2"; touch "$2"
}
E=crates/doc/src/eval_surface.rs
one solidcraft-doc $E 'if count > MAX_CHAIN_CURVES {' 'if ids.is_some() && count > MAX_CHAIN_CURVES {' all_of_a_sketchs_curves_extended_up_to_are_counted_first
one solidcraft-engine $E 'curves_to_extend_to(&shown, c.curves.as_deref(), in_space)?' 'curves_to_extend_to(&shown, c.curves.as_deref().filter(|ids| !ids.is_empty()), in_space)?' an_extension_whose_curves_are_all_trimmed_away_takes_no_other
exit $bad

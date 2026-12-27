#!/bin/bash
# red.sh: kept parts are no longer put on the exact union. The spline test must fail with the refusal's own words; the arc test's result is printed.
F=crates/doc/src/eval_loft_shape.rs
[ "$(grep -c 'saved || kept' $F)" = 1 ] || { echo "RED: the line to break is not there"; exit 2; }
sed -i 's/saved || kept/saved \&\& (kept || saved)/' $F
cargo test -p solidcraft-engine --test integration -- kept_between_two_of_them > red.out 2>&1; r=$?
git checkout -q -- $F; tail -40 red.out; grep -q 'waves_on_knots.*FAILED' red.out && grep -q 'does not lie on a loft wall' red.out && [ $r -ne 0 ]; x=$?; rm -f red.out; exit $x

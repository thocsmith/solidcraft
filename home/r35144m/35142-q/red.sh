#!/bin/bash
# red.sh: at the commit with the test and without the fix the test must fail with the refusal's own words
cargo test -p solidcraft-engine --test integration -- kept_between_two_of_them > red.out 2>&1; r=$?
tail -40 red.out; grep -q 'does not lie on a loft wall' red.out && [ $r -ne 0 ]; x=$?; rm -f red.out; exit $x

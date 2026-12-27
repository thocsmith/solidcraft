#!/bin/bash
# wall.sh: a wall that is made again is made on the common-knot rows too. The new ops test must fail at its first assertion.
F=solidcore/crates/solidcore-ops/src/sweep.rs
[ "$(grep -c 'LoftWalls::Refused$' $F)" = 1 ] || { echo "WALL: the line to break is not there"; exit 2; }
sed -i 's/LoftWalls::Refused$/LoftWalls::MadeAgain/' $F
(cd solidcore && cargo test -p solidcore-ops --test ops -- a_sheet_loft_whose_wall_is_made_again) > ~/wall.out 2>&1
git checkout -q -- $F; grep -E '^test |panicked|assertion|^error' ~/wall.out | cut -c1-300
grep -q 'a_sheet_loft_whose_wall_is_made_again_keeps_the_rows_as_given ... FAILED' ~/wall.out && grep -q 'assertion `left == right` failed' ~/wall.out

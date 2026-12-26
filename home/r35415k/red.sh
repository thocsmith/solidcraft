#!/bin/bash
# red.sh sc|eng: each fix taken back alone; its test must fail.
ok=1; F=solidcore/crates/solidcore-ops/src/surface_cvs/own_surface.rs
back() { # name, sed, folder, test, cargo arguments
  n=$1; sed -i "$2" $F; git diff --quiet && { echo "$n: the line to take back is not there"; ok=0; return; }
  (cd $3 && cargo test "${@:5}" -- $4) > ~/red-$n.out 2>&1; grep -E "^test |^error|panicked" ~/red-$n.out | head -20
  grep -q "^test .*$4.*FAILED" ~/red-$n.out && echo "$n: fails without the fix, as it must" || { echo "$n: NOT red"; ok=0; }
  git checkout -q -- $F; touch $F
}
axis='s/Held::U => Held::V,/Held::U => Held::U,/; s/Held::V => Held::U,/Held::V => Held::V,/'
case $1 in
  sc) back had 's/if !as_it_was \&\& turned.as_ref() != Some(\&old.surface) {/if !as_it_was {/' solidcore a_trim_that_comes_back_turned_over_is_left_alone -p solidcore-ops --test ops
      back side "$axis" solidcore the_pieces_of_a_sheet_used_backward_are_told_apart -p solidcore-ops --test ops;;
  eng) back loft "$axis" . a_face_cubic_both_ways_splits_along_a_line_that_is_not_flat -p solidcraft-engine --lib;;
esac
[ $ok = 1 ]

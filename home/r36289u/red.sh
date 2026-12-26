#!/bin/bash
# red.sh KIND: takes one part of the check back in the working tree and wants the named tests to fail by their own words.
F=crates/kernel-solidcore/src/surface_extend.rs; R=crates/kernel-solidcore/src/surface_ruled.rs
git checkout -q -- crates
case $1 in
  first) sed -i 's/let mut copy = lies && copies(tol)?;/let mut copy = lies;/' $F
    red="a_strip_along_a_direction_off_a_smooth_bend_is_built several_law_strips_with_one_at_a_smooth_bend a_strip_along_a_direction_off_a_sheets_edge_beside_its_own_face"
    green="a_strip_along_a_direction_back_along_a_face_beside_it_is_refused a_strip_much_shorter_than_the_probe_off_a_round_is_built";;
  second) sed -i 's/copy = lies && copies(near)?;/copy = lies;/' $F
    red="a_strip_much_shorter_than_the_probe_off_a_round_is_built"
    green="a_strip_along_a_direction_back_along_a_face_beside_it_is_refused";;
  across) sed -i 's/let either = matches!(mode, RuledMode::Direction(_));/let either = false;/' $R
    red="a_strip_along_a_direction_back_along_a_face_beside_it_is_refused a_strip_along_a_direction_off_a_sheets_edge_beside_its_own_face"
    green="a_strip_along_a_direction_off_a_smooth_bend_is_built";;
esac
git diff --quiet && { echo "nothing taken back"; exit 1; }
cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- surface_extend::tests::a_strip_ surface_extend::tests::several_law_strips_with surface_extend::tests::law_strips surface_extend::tests::a_law_strip surface_extend::tests::the_check_for > ~/red-$1.log 2>&1
grep -E "^test |panicked|not |would lie|along Vec3|error" ~/red-$1.log | cut -c1-260 | tail -80
bad=0
for t in $red; do grep -q "^test .*$t ... FAILED" ~/red-$1.log || { echo "NOT RED: $t"; bad=1; }; done
for t in $green; do grep -q "^test .*$t ... ok" ~/red-$1.log || { echo "NOT GREEN: $t"; bad=1; }; done
git checkout -q -- crates; exit $bad

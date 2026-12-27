#!/bin/bash
# This round's tests on the code before the fixes: each must fail. The fixes' own files are taken back, main's changes stay.
ok=1; was=bdc383c0a63e0916a57977aec83310ed4bf76caa
f="crates/doc/src/midsurface.rs crates/doc/src/midsurface/steps.rs solidcore/crates/cad-geom/src/level_change.rs"
git checkout -q $was -- $f || exit 1
sed -i 's/mid::left_out(&mb.body, &analysis, &chosen)?/mid::left_out_by(\&mb.body, \&analysis, \&points)?/' crates/doc/src/eval_surface.rs
cargo test -p solidcraft-engine --test integration --no-fail-fast -- midsurface_steps_tests > ~/old.out 2>&1; grep -E "^test |^error" ~/old.out
new="a_tab_on_a_side_that_is_not_square_is_connected three_thicknesses_that_meet_at_a_point_are_sewn_there four_thicknesses_that_meet_at_a_point_are_sewn_there three_thicknesses_at_a_point_on_a_leaning_side_are_sewn_there a_tab_anywhere_along_a_leaning_side_is_connected two_pads_that_touch_are_sewn_to_their_plate_and_to_each_other"
for n in $new; do grep -q "$n .*FAILED" ~/old.out && echo "$n: fails on the old code, as it must" || { echo "$n: NOT red"; ok=0; }; done
grep "^test " ~/old.out | grep FAILED | awk '{print $2}' | sed 's/.*:://' | while read n; do echo " $new " | grep -q " $n " || echo "$n: another test fails on the old code?"; done
git checkout -q HEAD -- crates solidcore; touch $f crates/doc/src/eval_surface.rs crates/doc/src/lib.rs
git diff --quiet HEAD && [ $ok = 1 ]

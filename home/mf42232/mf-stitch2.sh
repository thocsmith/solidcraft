#!/bin/bash
# Must-fail rows of #37078 / #42232: mf-stitch.sh NAME. Breaks one line, runs the tests that hold it, puts the file back.
case $1 in
gap) F=crates/doc/src/eval_surface.rs; S='s/^            kept.gaps_said = sides.tells_a_gap();$/            let _ = sides.tells_a_gap();/'; T="mutual_trim_names_the_narrow_gaps_beside_an_extended_side_once mutual_trim_warns_when_an_extension_ends_in_a_notch";;
twice) F=crates/doc/src/eval_surface.rs; S='s/^            a == b || (a.at.is_some.*$/            a == b/'; T=a_side_found_from_both_surfaces_is_told_once; C=solidcraft-doc;;
short) F=crates/doc/src/eval_surface.rs; S='s/^        if !kept.says_short(&slot)? {$/        if !kept.says_short(\&slot)? || true {/'; T="mutual_trim_of_three_tells_a_kept_end_left_short_beside_a_gap_once";;
both) F=crates/doc/src/eval_surface.rs; S='s/ || told_there(kept, at, &ends)?,$/ || told_there(kept, at, \&[])?,/'; T="a_folded_sheet_grown_down_at_each_end_is_named";;
*) echo "no row $1"; exit 0;;
esac
sed -i "$S" $F; git diff --stat; git diff --quiet && { echo "the line was not found"; exit 0; }
cargo test -p ${C:-solidcraft-engine} --lib --no-fail-fast -- $T; r=$?
git restore $F; exit $r

#!/bin/bash
# red2.sh: each fix of the review taken back alone; its own test must fail, for its own reason.
ok=1
back() { # name, file, perl, words the failure must hold, test
  n=$1; f=$2; perl -0pi -e "$3" $f; git diff --quiet && { echo "$n: the line to take back is not there"; ok=0; return; }
  git diff | grep '^[-+]' | cut -c1-200
  cargo test -p solidcraft-engine --lib -- $5 > ~/red-$n.out 2>&1; grep -E "^test |^error|panicked" -A3 ~/red-$n.out | cut -c1-400 | head -30
  if grep -q "^test .*$5.*FAILED" ~/red-$n.out && grep -qF -- "$4" ~/red-$n.out; then echo "$n: fails without the fix, as it must"; else echo "$n: NOT red"; tail -30 ~/red-$n.out | cut -c1-400; ok=0; fi
  git checkout -q -- $f; touch $f
}
N=crates/doc/src/eval_net_edit.rs
for w in "$@"; do case $w in
  paste) back paste $N 's/mb\.moves\(\)/Some(mb.support_frame())/g' "net_turned" a_saved_knot_and_its_sheet_are_pasted_from_a_transferred_body;;
  side) back side $N 's/unexplained\.unwrap_or\(older && !sense_kept\)/unexplained.unwrap_or(older || !sense_kept)/' "not refused" a_saved_knot_is_refused_where_a_reverse_normal_that_tells_no_side_reads_as_a_swap;;
  tool) back tool $N 's/bodies\.contains\(&mb\.name\) && keeps_to_its_faces\(kind\)/false/' "net_turned" a_saved_knot_follows_a_swap_by_a_feature_that_names_another_body;;
  match) back match $N 's/(FeatureKind::SurfaceMatch \{ \.\. \} if touched\.is_some\(\))/$1 && false/' "net_turned" a_saved_knot_stays_where_a_match_of_its_neighbour_turned_the_sheet_over;;
  name) back name $N 's/turned = Some\(false\);/turned = turned.or(None);/' "net_turned" a_saved_knot_is_not_told_by_a_reverse_normal_of_a_removed_sheet_of_the_same_name;;
esac; done
[ $ok = 1 ]

#!/bin/bash
# red.sh every|same : the rule for a surface body's edges put back for every offset (every: solving each end anew, as before
# the fix; same: an end on its own turn kept as given), and the shells tested so. Prints each end that is solved for.
F=solidcore/crates/solidcore-offset/src/offset/offset_geometry_creation.rs
sed -i 's/Some(own) if executive.moves_open_sheet() \&\& /Some(own) if /' $F
[ "$1" = same ] || sed -i 's/return Ok(if itself { t } else { at });/eprintln!("TURN given {t:e} solved {at:e} apart {:e} own {:e} to {:e} end {own_end:e} itself {itself}", at - t, own.min(), own.max()); return Ok(at);/' $F
git diff --stat; git diff --quiet && { echo "nothing changed"; exit 3; }
cargo test -p solidcraft-engine --lib --no-fail-fast -- $2 > ~/red.log 2>&1; r=$?
git checkout -q HEAD -- $F
grep -E '^(error|test |test result)|against|the wall is as thick' ~/red.log | cut -c1-300 | tail -40
echo "ends solved for:"; grep -c '^TURN' ~/red.log; grep '^TURN' ~/red.log | sort | uniq -c | sort -rn | head -150
exit $r

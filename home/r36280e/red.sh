#!/bin/bash
# The container writer as it was (each feature as it stands in the open design): both tests must fail.
set -e
F=crates/io/src/design.rs
grep -c 'replace(&in_file, replacements)' $F
sed -i 's/replace(&in_file, replacements)/replace(in_file.feature, replacements)/' $F
bad=0
cargo test -p solidcraft-io --lib -- a_containers_varying_thickness && bad=1
cargo test -p solidcraft-engine --lib -- a_varying_thickness_0_69_2_edited_around_is_dropped && bad=1
git checkout -q -- $F
[ $bad = 0 ] && echo "RED AS INTENDED"
exit $bad

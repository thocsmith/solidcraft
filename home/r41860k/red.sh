#!/bin/bash
# red.sh WHICH...: each fix taken back alone; its test must fail.
ok=1; O=solidcore/crates/solidcore-ops/src/surface_cvs/own_surface.rs; C=solidcore/crates/solidcore-kernel/src/curve/from_parameters.rs; N=crates/doc/src/eval_net_edit.rs
back() { # name, file, sed, folder, test, cargo arguments
  n=$1; f=$2; sed -i "$3" $f; git diff --quiet && { echo "$n: the line to take back is not there"; ok=0; return; }
  (cd $4 && cargo test "${@:6}" -- $5) > ~/red-$n.out 2>&1; grep -E "^test |^error|panicked" ~/red-$n.out | head -20
  grep -q "^test .*$5.*FAILED" ~/red-$n.out && echo "$n: fails without the fix, as it must" || { echo "$n: NOT red"; ok=0; }
  git checkout -q -- $f; touch $f
}
for w in "$@"; do case $w in
  gap) back gap $O 's/gap.is_some_and(|gap| gap <= edge.tolerance)/gap.is_some()/' solidcore a_side_is_moved_only_as_far_as_its_edge_still_lies_on_it -p solidcore-ops --test ops;;
  cancel) back cancel $O 's/if crate::cancel::is_cancelled() {/if false {/' solidcore own_surfaces_stops_when_cancelled -p solidcore-ops --test ops;;
  whole) back whole $C 's/Ok(gap.is_some_and(|gap| gap <= within).then_some(uv))/Ok(gap.map(|_| uv))/' solidcore a_run_near_the_line_at_places_only_is_not_the_line_s -p solidcore-kernel --lib;;
  turned) back turned $O 's/uv: if turned {/uv: if false {/' solidcore the_pieces_of_a_sheet_used_backward_are_told_apart -p solidcore-ops --test ops;;
  nets) back nets $N 's/^    if runs_swapped {.*$/    if net_kept { Some(NetRuns::AsMade) } else if net_swapped { Some(NetRuns::Transposed) } else { (changed <= 1 \&\& !runs_swapped).then_some(NetRuns::AsMade) }/' . a_split_keeps_its_direction_when_a_rebuild_before_it_trades_u_and_v -p solidcraft-engine --lib;;
  square) back square $N 's/^    if runs_swapped {.*$/    if changed <= 1 { Some(NetRuns::AsMade) } else { (net_swapped \&\& !sense_kept \&\& runs_swapped).then_some(NetRuns::Transposed) }/' . a_split_of_a_net_the_same_both_ways_keeps_its_direction_or_is_refused -p solidcraft-engine --lib;;
  grown) back grown crates/doc/src/eval_surface.rs 's/Traced::step(kernel::transform_matrix(&grown.body, back)?, &\[&grown\])/Traced::step(kernel::transform_matrix(\&grown.body, back)?, \&[\&own.traced()])/' . a_wall_grown_to_meet_an_extension_gets_its_own_surface_where_its_part_stands -p solidcraft-engine --lib;;
  history) # the sources as they were at the old head, under the new engine tests
    old=e1e24ab646b637aa3e03384368b9b3127c9e321c; git cat-file -e $old || git fetch -q --depth 1 origin $old
    paths="crates/doc/src crates/kernel-api/src crates/kernel/src crates/kernel-solidcore/src solidcore/crates/solidcore-kernel/src solidcore/crates/solidcore-ops/src"
    git checkout -q $old -- $paths; cargo test -p solidcraft-engine --lib --no-fail-fast -- a_wall_the_trim_does_not_cut two_bodies_on_one_wall > ~/red-history.out 2>&1
    grep -E "^test |^error|panicked" ~/red-history.out | head -20
    for t in a_wall_the_trim_does_not_cut two_bodies_on_one_wall; do grep -q "^test .*$t.*FAILED" ~/red-history.out && echo "$t: fails at the old head, as it must" || { echo "$t: NOT red"; ok=0; }; done
    git checkout -q HEAD -- $paths; git ls-files $paths | xargs touch;;
esac; done
[ $ok = 1 ]

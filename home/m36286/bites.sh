#!/bin/bash
# Each part of the change taken out: green only when every test named for it then runs and fails
bad=0
# each point of an edge extends the sheet the one before made, as in 0.74.0
bash ~/bite.sh ~/unfix.patch "points_on_one_edge_are_one_pick points_on_one_edge_are_one_pick_up_to_a_plane_and_beside_another_edge" \
  test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- points_on_one_edge || bad=1
# the places of a varying distance left as they are where the sheet goes to another component or a copy
bash ~/bite.sh ~/places-stay-put.patch "extend_distances_stay_on_the_sheet_when_its_part_moves" \
  test -p solidcraft-engine --lib --no-fail-fast -- extend_distances_stay || bad=1
exit $bad

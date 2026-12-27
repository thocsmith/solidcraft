#!/bin/bash
# every_wall taken out of the two ways main thickens several sheets: green only when both tests then run and fail
bash ~/bite.sh ~/unfix.patch "a_taper_over_two_squares_that_touch_at_a_corner a_wall_mitred_across_an_open_fold_names_every_edge_it_stands_on" \
  test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- a_taper_over_two_squares a_wall_mitred_across

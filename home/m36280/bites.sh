#!/bin/bash
# Each part of the change taken out: green only when every test named for it then runs and fails
bad=0
# every_wall taken out of the two ways main thickens several sheets
bash ~/bite.sh ~/unfix.patch "a_taper_over_two_squares_that_touch_at_a_corner a_wall_mitred_across_an_open_fold_names_every_edge_it_stands_on" \
  test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- a_taper_over_two_squares a_wall_mitred_across || bad=1
# the places kept in the feature's component, as before
bash ~/bite.sh ~/places-in-component.patch "a_varying_thickness_stays_on_its_sheet_when_the_sheets_part_moves the_places_of_a_varying_thickness_are_all_on_the_first_sheet a_varying_thickness_is_kept_on_a_sheet_given_by_its_feature_or_by_a_copys_name" \
  test -p solidcraft-engine --lib --no-fail-fast -- varying_thickness the_places_of || bad=1
# the places on the sheet, but left as they are where the sheet goes to another component or a copy
bash ~/bite.sh ~/places-stay-put.patch "a_varying_thickness_stays_on_its_sheet_in_another_component_and_pasted" \
  test -p solidcraft-engine --lib --no-fail-fast -- a_varying_thickness_stays_on_its_sheet || bad=1
# an edit that leaves the places on a sheet that is gone, let through
bash ~/bite.sh ~/places-gone-unsaid.patch "a_varying_thickness_whose_sheet_is_gone_is_given_again" \
  test -p solidcraft-engine --lib --no-fail-fast -- a_varying_thickness_whose_sheet || bad=1
exit $bad

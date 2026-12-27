#!/bin/bash
# Each fix taken out: green only when every test named for it then runs and fails
bad=0
# the note after two edits in a row, and an edit that names no body
bash ~/bite.sh ~/unfix.patch "a_varying_offset_distance_stays_with_its_pick_through_an_edit an_offset_edit_without_a_body_reads_its_saved_places_where_its_sheet_is_shown" \
  test -p solidcraft-engine --lib --no-fail-fast -- a_varying_offset_distance_stays_with_its_pick an_offset_edit_without_a_body || bad=1
# the places left where they are when the picks go onto the sheet and with it
bash ~/bite.sh ~/places-not-with-picks.patch "a_varying_offset_distance_stays_on_its_sheet_when_the_sheets_part_moves a_varying_offset_distance_stays_on_its_sheet_in_another_component_and_pasted a_varying_offset_distance_is_placed_on_the_sheet_that_is_offset" \
  test -p solidcraft-engine --lib --no-fail-fast -- a_varying_offset_distance || bad=1
# an edit that leaves the places on a sheet that is gone, let through
bash ~/bite.sh ~/places-gone-unsaid.patch "a_varying_offset_distance_whose_sheet_is_gone_is_given_again a_varying_thickness_whose_sheet_is_gone_is_given_again" \
  test -p solidcraft-engine --lib --no-fail-fast -- whose_sheet_is_gone || bad=1
exit $bad

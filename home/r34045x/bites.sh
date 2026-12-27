#!/bin/bash
# the two fixes taken out: green only when both tests then run and fail
bash ~/bite.sh ~/unfix.patch "a_varying_offset_distance_stays_with_its_pick_through_an_edit an_offset_edit_without_a_body_reads_its_saved_places_where_its_sheet_is_shown" \
  test -p solidcraft-engine --lib --no-fail-fast -- a_varying_offset_distance_stays_with_its_pick an_offset_edit_without_a_body

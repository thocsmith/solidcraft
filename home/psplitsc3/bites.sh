#!/bin/bash
# The fix taken out (a flat tool's reach in lengths, not in its axes' parameters): green only when every test named then runs and fails
bad=0
(cd solidcore && bash ~/bite.sh ~/unfix.patch "a_plane_box_of_lengths_covers_them" \
  test -p solidcore-kernel --lib --no-fail-fast -- a_plane_box_of_lengths) || bad=1
(cd solidcore && bash ~/bite.sh ~/unfix.patch "a_plane_over_lengths_reaches_them_whatever_its_axes" \
  test -p solidcore-ops --lib --no-fail-fast -- a_plane_over_lengths) || bad=1
bash ~/bite.sh ~/unfix.patch "a_plane_tool_reaches_as_far_with_short_or_long_axes" \
  test -p solidcraft-smlib --lib --no-fail-fast -- a_plane_tool_reaches || bad=1
bash ~/bite.sh ~/unfix.patch "a_face_of_a_scaled_body_whose_surface_cuts_the_sheet_is_left_out a_flat_face_of_a_scaled_sheet_splits_as_far_as_its_plane" \
  test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- a_face_of_a_scaled_body a_flat_face_of_a_scaled_sheet || bad=1
bash ~/bite.sh ~/unfix.patch "a_mutual_trim_with_a_scaled_wall_saved_by_0_74_0_opens_as_saved_and_undo_trims_both an_extension_up_to_a_scaled_wall_that_cuts_the_sheet_saved_by_0_74_0_is_kept_and_said an_extension_up_to_a_scaled_wall_whose_plane_meets_a_far_leg_saved_by_0_74_0_is_kept_and_said a_wall_scaled_down_trims_a_sheet_and_splits_a_body" \
  test -p solidcraft-engine --lib --no-fail-fast -- scaled_flat_tool_saved || bad=1
exit $bad

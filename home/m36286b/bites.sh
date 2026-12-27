#!/bin/bash
# The move of the places taken out: green only when the named test then runs and fails
# (the places of a varying distance left as they are where the sheet goes to another component or a copy)
bash ~/bite.sh ~/places-stay-put.patch "extend_distances_stay_on_the_sheet_when_its_part_moves" \
  test -p solidcraft-engine --lib --no-fail-fast -- extend_distances_stay

#!/bin/bash
# A ribbon that winds one and a quarter turns, 8 up a turn, its outer edge extended straight up: 5 up
# the strip is clear of itself (area 378.94 + 549.69), 12 up it covers itself over a quarter turn.
for d in 5 12; do echo "== $d up"; ~/cli-new eval ~/helix$d.json 2>&1 | grep -E '"area_mm2"|error|cross|cover' | head -8; done; exit 0

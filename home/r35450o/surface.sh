#!/bin/bash
# surface.sh: 600 cones along the surface with the CLI before the change, then after it: the same holes, to the last digit, and no other.
python3 -I ~/cones.py ~/cli-old surface 600 > ~/surface-old.txt; cat ~/surface-old.txt
python3 -I ~/cones.py ~/cli-new surface 600 --gaps-known ~/surface-old.txt

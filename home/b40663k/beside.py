# python3 beside.py CLI: the edge a T-spline side takes on the line after a blend beside the line
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from measure import *
for first, b in (("open", "A"), ("shared", "D")):
    for c in ("solid.fillet", "solid.chamfer"):
        size = {"radius": 2} if c == "solid.fillet" else {"distance": 2}
        for o in ("g0", "g1", "g2"):
            show(f"beside {first} {c} {o}", star4(first) + [cmd(c, body=b, edges=[[-24, -32, 10]], **size)] + sheet([0, 0, 10], o))

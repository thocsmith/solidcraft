#!/usr/bin/env python3
"""next.py CLI WORKDIR: what comes after an edit of a wall beside an end on its NURBS form, against the same beside the plane.
Each row: the volume with the plane end, with the converted end whose net the edit left, and with 16 spans (which never left it)."""
import json, subprocess, sys, os
cli, D = sys.argv[1:3]; os.makedirs(D, exist_ok=True)
def C(c, **p): return {"command": c, "params": p}
W, T = [70, 8, 10], [70, 0, 20]
S = [C("sketch.create", plane="XY", name="LS"), C("sketch.spline.fit_point", points=[[60, 0], [70, 8], [80, 0], [70, -8]], periodic=True), C("sketch.finish"), C("solid.extrude", sketch="LS", distance=20, body_name="Lens")]
cap = C("surface.convert_to_nurbs", faces=[T])
out = C("surface.remove_knots", face=W, tolerance=0.01)
def rb(n): return C("surface.rebuild", faces=[W], degree={"u": 3, "v": 1}, spans={"u": n, "v": 1}, tolerance=0.05)
rim = [60, 0, 20]
nxt = {
 "nothing": [],
 "hole": [C("solid.cylinder", base=[70, 0, -1], radius=1, height=40, axis=[0, 0, 1], operation="cut", targets=["Lens"])],
 "cut at the tip": [C("solid.box", length=10, width=10, height=10, corner=[78, -5, 15], operation="cut", targets=["Lens"])],
 "join a pad": [C("solid.box", length=4, width=4, height=5, corner=[68, -2, 20], operation="join", targets=["Lens"])],
 "fillet the rim": [C("solid.fillet", edges=[rim], radius=0.5)],
 "chamfer the rim": [C("solid.chamfer", edges=[rim], distance=0.5)],
 "shell": [C("solid.shell", faces=[T], thickness=1)],
 "offset the wall": [C("solid.offset_face", faces=[W], distance=0.5)],
 "offset the end": [C("solid.offset_face", faces=[T], distance=1)],
 "insert a knot": [C("surface.insert_knot", face=W, direction="u", value=0.3)],
 "rebuild again": [rb(8)],
 "insert in the end": [C("surface.insert_knot", face=T, direction="u", value=5)],
 "mirror and move": [C("solid.move", bodies=["Lens"], translate=[5, 5, 5])],
}
m = C("inspect.measure", body="Lens")
def vol(name, cmds):
    f = f"{D}/{name}.json"; json.dump({"commands": cmds}, open(f, "w"))
    r = subprocess.run([cli, "run", f], capture_output=True, text=True, timeout=300)
    if r.returncode: return "REFUSED " + r.stderr.strip().replace("\n", " ")[-170:]
    return json.loads(r.stdout)["total"]["volume_mm3"]
bad = 0
for n, after in nxt.items():
    k = n.replace(" ", "-")
    a = vol(f"{k}-plane", S + [out] + after + [m]); b = vol(f"{k}-left", S + [cap, out] + after + [m]); c = vol(f"{k}-held", S + [cap, rb(16)] + after + [m])
    same = isinstance(b, float) and ((isinstance(a, float) and abs(a - b) < 1e-5 * a) or (isinstance(c, float) and abs(c - b) < 1e-5 * c))
    ok = same or (not isinstance(b, float) and not isinstance(c, float) and "natural domain" not in b)
    bad += not ok
    print("ok " if ok else "BAD", n, "| plane", a, "| left", b, "| held", c)
print("bad:", bad); sys.exit(bool(bad))

# tube_saved.py CLI: an elliptical wall stitched to its floor and matched, saved by 0.75.0 (twisted, 1136.2 mm2, one face), opened,
# edited to G2, then asked to keep the floor. By hand: wall 51.054*25 = 1276.35, floor 60 pi = 188.50, both 1464.85.
import json, os, subprocess, sys
D = os.path.dirname(os.path.abspath(__file__)) + "/"
c = lambda command, **p: {"command": command, "params": p}
edit = lambda **s: c("timeline.edit", feature="Match", set=s)
look = c("inspect.measure")
steps = [c("doc.open", path=D + "tube-0750.sc"), look, edit(order="g2"), look, edit(keep_other_faces=True), look, edit(order="g1"), look]
json.dump({"commands": steps}, open(D + "tube.json", "w"))
r = subprocess.run([sys.argv[1], "run", D + "tube.json", "--results"], capture_output=True, text=True)
print("exit", r.returncode, r.stderr[-1500:])
if r.returncode: sys.exit(1)
x = json.loads(r.stdout); x = x["results"] if isinstance(x, dict) else x
got = [next((b["area_mm2"], b["kernel"]["faces"]) for b in s["bodies"] if b["name"] == "F") for s in x if "bodies" in s and "total" in s]
print("opened, G2, floor kept, G1:", got)
near = lambda g, a, n: abs(g[0] - a) < 0.1 and g[1] == n
ok = (near(got[0], 1136.2078, 1) or near(got[0], 1276.35, 1)) and near(got[1], 1276.35, 1) and near(got[2], 1464.85, 2) and near(got[3], 1464.85, 2)
print("as by hand" if ok else "NOT as by hand"); sys.exit(not ok)

"""times.py CLI: how long an Intersection Curve takes with and without past_edge, on a large pair of sheets (2 m)."""
import json, math, statistics, subprocess, sys, tempfile, time, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shapes import *
XZ = dict(origin=[0, 0, 0], x_dir=[1, 0, 0], y_dir=[0, 0, 1])
n = 200
wave = lambda i, a, k: a * math.sin(k * math.pi * i / n)
# A spline floor 2000 x 1000 (its waves along x), and a spline wall along x standing on it or short of it.
def floor_spline():
    pts = [[-1000 + 10 * i, wave(i, 15, 6)] for i in range(n + 1)]
    return [cmd("sketch.create", name="SFloor", plane=XZ), cmd("sketch.spline.fit_point", points=pts), cmd("sketch.finish"),
            cmd("surface.extrude", sketch="SFloor", distance=1000, direction="symmetric", body_name="Floor", curves=["s1"])]
def wall_spline(z): return spline_wall("Wall", [(-990 + 9.9 * i, wave(i, 60, 4)) for i in range(n + 1)], z, 400)
# The same in 40 flat strips each.
def floor_strips():
    pts = [[-1000 + 50 * i, 15 * (i % 2)] for i in range(41)]
    return [cmd("sketch.create", name="SFloor", plane=XZ), cmd("sketch.line", points=pts, closed=False), cmd("sketch.finish"),
            cmd("surface.extrude", sketch="SFloor", distance=1000, direction="symmetric", body_name="Floor", curves=[f"l{i+1}" for i in range(40)])]
def wall_strips(z): return bent_wall("Wall", [(-990 + 49.5 * i, 40 * (i % 2)) for i in range(41)], z, 400)
def curve(**k): return [cmd("sketch.create", plane="XY", name="Curve"), cmd("sketch.intersection_curve", a=dict(body="Wall"), b=dict(body="Floor"), **k), cmd("sketch.finish")]
def run(commands):
    with tempfile.TemporaryDirectory() as d:
        f = os.path.join(d, "c.json"); json.dump({"commands": commands}, open(f, "w"))
        t = time.time(); r = subprocess.run([sys.argv[1], "run", f], capture_output=True, text=True, timeout=1500); return time.time() - t, r
bad = 0
for what, floor, wall in (("splines", floor_spline, wall_spline), ("40 strips each", floor_strips, wall_strips)):
    for case, z, k in (("crossing, without", -50, {}), ("crossing, past_edge", -50, {"past_edge": True}), ("50 mm short, past_edge", 50, {"past_edge": True})):
        if k and len(sys.argv) > 2: continue
        base, whole = [], []
        for _ in range(3):
            base.append(run(floor() + wall(z))[0]); t, r = run(floor() + wall(z) + curve(**k)); whole.append(t)
        if r.returncode: bad = 1
        print(f"TIME {what}, {case}: {statistics.median(whole) - statistics.median(base):.2f} s for the curve ({statistics.median(whole):.2f} s with the sheets), exit {r.returncode} {(r.stderr or r.stdout)[-300:] if r.returncode else ''}", flush=True)
sys.exit(bad)

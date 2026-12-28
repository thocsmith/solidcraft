#!/usr/bin/env python3
"""saved.py OLD NEW cases.json: designs saved by OLD, opened by NEW, then undone and redone; edited (the tool's sheet made 2 longer) and
the edit undone; and with something unrelated added. SAVED -> REBUILT is what each step has to show; exit 1 where one doesn't.
A body kept as it was saved stays through edits of the features before it: the open says so ("edits of earlier features will not change it").
Faces are the kernel's: the merged count of a kept sheet drops the lines of a Split Face, on main too (0.69.2's design opened by main).
A solid that differs only in how its faces are divided is shown as rebuilt, without a word, on main too (differing() in open_saved_model.rs)."""
import json, os, subprocess, sys, tempfile
old, new, cases = sys.argv[1:4]; new_is_old = os.path.realpath(old) == os.path.realpath(new)
C = {c["name"]: c["commands"] for c in json.load(open(cases))["cases"]}
M = {"command": "inspect.measure", "params": {}}
def c(n, **p): return {"command": n, "params": p}
def run(cli, cmds, save=None):
    with tempfile.TemporaryDirectory() as d:
        json.dump({"commands": cmds}, open(d+"/s.json", "w"))
        r = subprocess.run([cli, "run", d+"/s.json", "--param-check", "strict", "--results", "--allow-errors"]+(["--save", save] if save else []), capture_output=True, text=True, timeout=120)
    try: j = json.loads(r.stdout)
    except ValueError: j = {}
    res = j.get("results", []) if isinstance(j, dict) else j; ms = [x for x in res if isinstance(x, dict) and "body_count" in x]
    return r.returncode, ms, json.dumps(res), (r.stderr.strip().splitlines() or [""])[-1][:300]
def val(m, body, what): return next((round(abs(b.get("area_mm2") or 0), 3) if what == "area" else b["kernel"]["faces"] for b in m["bodies"] if b["name"] == body), None)
T = [  # case, body, what, saved, rebuilt (None: refused by the new rule, a known limit)
    ("new-u 0..10 a1 low", "U", "area", 775, 850), ("new-u 30..40 a-1 low", "U", "area", 775, 850), ("new-u 30..45 a1 low", "U", "area", 651.111, 851.111),
    ("new-tongue rest, by region", "U", "area", 600, 1300), ("new-leg with a hole, hole to inner side", "U", "area", 733.1, 845.6),
    ("new-mutual u 0..10 -5 extend False", "U", "area", 775, 850), ("new-list, wall and a plane that cross one point 0", "U", "area", 649.063, 724.063),
    ("new-extend tall 0..10 ", "U", "area", 1375, 1450), ("new-extend, a sheet apart in the body", "U", "area", 1475, 1550),
    ("new-two picked faces 0..10, a known limit", "B", "faces", 12 if new_is_old else 11, 11), ("new-split face of a sheet, spline 0..10", "U", "faces", 3, 2),
    ("new-tongue rest, one point, a known limit", "U", "area", 650, 1350), ("new-tongue one point 5 35, a known limit", "U", "area", 700, None),
    ("old-u -0.001..10.001 a1 low", "U", "area", 850, 850), ("old-u 2..8 a1 low", "U", "area", 834, 834), ("old-u 10..30 a1 low", "U", "area", 700, 700),
    ("old-u plane 0..10 low", "U", "area", 700, 700), ("old-hole 15..25 a1 5", "U", "area", 750, 750), ("old-hole 0..25 a1 5", "U", "area", 765.66, 765.66),
    ("old-extend both 0..10 ", "U", "area", 1375, 1375), ("old-extend tall 0..10 law", "U", "area", 1450, 1450), ("old-to object two 0..10", "X", "area", 375, 375),
    ("old-to object joined 0..10", "X", "area", 315, 315), ("old-trough touches 5", "U", "area", 1600, 1600)]
bad = 0
for name, body, what, was, now in T:
    if new_is_old: now = was
    with tempfile.TemporaryDirectory() as d:
        f = d+"/f.sc"; cmds = [json.loads(json.dumps(x)) for x in C[name]]
        w = next(x for x in cmds if x["command"] == "surface.extrude" and x["params"].get("body_name") == "W"); w["params"]["name"] = "Tool"
        rc, ms, _, e = run(old, cmds+[M], f)
        if rc or not ms: print(f"BAD {name}: the old one doesn't save it: {e}"); bad += 1; continue
        O = c("doc.open", path=f); longer = c("timeline.edit", feature="Tool", set={"extent.distance": str(w["params"]["distance"]+2)})
        seen = {}
        rc, ms, text, e = run(new, [O, M, c("edit.undo"), M, c("edit.redo"), M] if now != was else [O, M]); note = "came out differently" in text
        for k, m in zip(("opened", "undone", "redone"), ms): seen[k] = val(m, body, what)
        seen["said"] = note; err = "" if not rc else e
        rc, ms, _, e = run(new, [O, c("solid.box", length=1, width=1, height=1, corner=[200, 200, 200]), M]); seen["box added"] = val(ms[0], body, what) if ms else e
        rc, ms, _, e2 = run(new, [O, longer, M, c("edit.undo"), M])
        for k, m in zip(("edited", "edit undone"), ms): seen[k] = val(m, body, what)
        if len(ms) < 2: err += " | edit: "+e2
    want = dict(opened=was, said=now != was, edited=was)
    want["box added"] = was; want["edit undone"] = was
    if now != was: want.update(undone=now, redone=was)
    miss = [k for k, v in want.items() if (seen.get(k) != v if v is None or isinstance(v, bool) or seen.get(k) is None or isinstance(seen[k], str) else abs(seen[k]-v) > 2e-3)]
    if now is None: print(f"LOOK {name}: {seen} {err}"); continue
    bad += bool(miss); print(f"{'BAD ' if miss else 'ok  '}{name}: {seen}"+(f"  WANTED {({k: want[k] for k in miss})} {err}" if miss else ""))
print("PROBLEMS" if bad else "no problems", bad); sys.exit(bool(bad))

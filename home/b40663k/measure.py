# python3 measure.py CLI [CASE]: what a build makes of picks where an open edge and a shared one lie on each other
import json, os, subprocess, sys, tempfile
CLI = sys.argv[1]; only = sys.argv[2] if len(sys.argv) > 2 else ""
def cmd(c, **p): return {"command": c, "params": p}
def go(cmds, save=None, inp=None):
    with tempfile.TemporaryDirectory() as d:
        json.dump({"commands": cmds}, open(d + "/s.json", "w"))
        a = [CLI, "run", d + "/s.json", "--param-check", "strict", "--results", "--json-out", d + "/r.json"]
        if inp: a += ["--in", inp]
        if save: a += ["--save", save]
        p = subprocess.run(["nice", "-n", "15"] + a, capture_output=True, text=True, timeout=600)
        try: r = json.load(open(d + "/r.json"))
        except Exception: r = {}
        r = r if isinstance(r, list) else r.get("results", [])
        return p.returncode, p.stderr.strip()[-330:], [i.get("result", i) for i in r]
def wall(name, a, b, z=0, h=20):
    s = "Sk" + name
    pl = "XY" if z == 0 else {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    return [cmd("sketch.create", plane="XY", name=s), cmd("sketch.line", points=[list(a), list(b)]), cmd("sketch.finish"),
            cmd("surface.extrude", sketch=s, curves=["l1"], distance=h, body_name=name)] + ([cmd("solid.move", bodies=[name], translate=[0, 0, z])] if z else [])
st = lambda *b: cmd("surface.stitch", bodies=list(b))
A, B, C, D = ((0,0),(40,0)), ((0,0),(0,40)), ((0,0),(-24,-32)), ((-24,-32),(-50,-32))
star = wall("A", *A) + wall("B", *B) + wall("C", *C) + [st("A", "B", "C")]
star4 = lambda first: star + wall("D", *D) + [st(*(("A", "D") if first == "open" else ("D", "A")))]
row = wall("A", *A) + wall("B", *B) + wall("E", (40,0), (40,30)) + [st("E", "A", "B")]
L = [cmd("sketch.create", plane="XY", name="LS"), cmd("sketch.line", points=[[0,0],[0,60],[-60,60],[-60,-60],[60,-60],[60,0]], closed=True), cmd("sketch.finish"),
     cmd("solid.extrude", sketch="LS", distance=20, operation="new", body_name="L")]
def sheet(pt, order): return [cmd("surface.tspline", size=[20,20], spans=[4,4], degree=3, centred=False, name="Sheet"), cmd("surface.tspline.attach", feature="Sheet", side="t0", edges=[pt], order=order)]
def areas(r): return [(b["name"], round(b.get("area_mm2") or 0, 3), round(b.get("volume_mm3") or 0, 3)) for b in r[-1]["bodies"]] if r else None
def show(n, cmds, pick=areas):
    if only and not n.startswith(only): return
    rc, err, r = go(cmds + [cmd("inspect.measure")]); print(n, "|", rc, pick(r) if rc == 0 else err, flush=True)
if __name__ == "__main__":
    for first, b in (("open", "A"), ("shared", "D")):
        for o in ("g0", "g1", "g2"): show(f"ts {first} {o}", star4(first) + sheet([0,0,10], o))
        show(f"ts {first} order", star4(first) + sheet([0,0,10], "g1") + [cmd("surface.tspline.edge_order", feature="Sheet", side="t0", edge=[0,0,10], order="g0")])
        for t, kw in (("round", dict(radius=2)), ("two", dict(type="two_distance", distance=2, distance2=3)), ("two flip", dict(type="two_distance", distance=2, distance2=3, flip=True)), ("two eq", dict(type="two_distance", distance=2, distance2=2))):
            show(f"fillet {t} {first}", star4(first) + [cmd("surface.reverse_normal", body=b), cmd("solid.fillet", body=b, edges=[[0,0,10]], **kw)])
        show(f"unstitch {first}", star4(first) + [cmd("surface.unstitch", body=b, edges=[[0,0,10]])])
        for who in ("L", b):
            idx = lambda r: next(i["index"] for i in r[-1]["edges"] if abs(i["mid"][0]) + abs(i["mid"][1]) < 1e-9)
            if only and not "weld".startswith(only): continue
            i = idx(go(star4(first) + L + [cmd("model.edges", body=who)])[2])
            show(f"weld {first} on {who} edge {i}", star4(first) + L + [cmd("weld.create", weld_type="fillet", size={"a": 3}, picks={"line": [{"body": who, "index": i, "edge": [0,0,10]}]}), cmd("weld.to_bodies")])
    for pt in ([40,0,0], [40,0,10], [30,0,0]):
        for o in ("g0", "g1"): show(f"corner {pt} {o}", row + sheet(pt, o))
        show(f"corner fillet {pt}", row + [cmd("solid.fillet", body="E", edges=[pt], radius=2)])
    two = wall("A", *A) + wall("B", *B) + [st("A", "B")]
    for t, kw in (("2 3", dict(distance=2, distance2=3)), ("2 3 flip", dict(distance=2, distance2=3, flip=True)), ("2 2", dict(distance=2, distance2=2))):
        show(f"plain two {t}", two + [cmd("solid.fillet", body="A", edges=[[0,0,10]], type="two_distance", **kw)])

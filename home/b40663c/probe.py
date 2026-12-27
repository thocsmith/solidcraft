# python3 probe.py CLI grid.json.gz: two findings of run 52006984233, on CLI. Always exits 0; prints PROBE lines.
import gzip, json, os, subprocess, sys, tempfile
cli, path = sys.argv[1:3]
g = {c["name"]: c["commands"] for c in json.load(gzip.open(path, "rt"))}
def run(cmds):
    with tempfile.TemporaryDirectory() as d:
        s, o = d + "/s.json", d + "/o.json"
        json.dump({"commands": cmds + [{"command": "inspect.measure", "params": {}}]}, open(s, "w"))
        p = subprocess.run([cli, "run", s, "--param-check", "strict", "--results", "--json-out", o], capture_output=True, text=True, timeout=400)
        why = " || ".join(l for l in p.stderr.splitlines() if l.startswith("WHY"))[-900:]
        if p.returncode: return "REFUSED " + " ".join(l for l in p.stderr.splitlines() if not l.startswith("WHY"))[-230:] + (" " + why if why else "")
        r = json.load(open(o)); r = r if isinstance(r, list) else r["results"]
        return str([(b["name"], b["kernel"]["shells"], b["kernel"]["faces"], b["kernel"]["edges"], b["kernel"]["vertices"], round(b["area_mm2"] or 0, 4)) for b in r[-1]["bodies"]])
c = lambda n, **k: {"command": n, "params": k}
fold = [c("sketch.create", plane="YZ", name="AS"), c("sketch.line", points=[[0, 0], [10, 10]], ids=["l0"]), c("sketch.line", points=[[10, 10], [0, 20]], ids=["l1"]), c("sketch.finish"),
        c("surface.extrude", sketch="AS", curves=["l0", "l1"], distance=20, direction="symmetric", body_name="A"),
        c("sketch.create", plane="YZ", name="BS"), c("sketch.line", points=[[-10, 0], [15, 0], [15, 20], [-10, 20]], closed=True), c("sketch.finish"), c("surface.patch", sketch="BS", body_name="B")]
for k in ({"distance2": 2}, {"distance2": 2, "flip": True}, {"angle": "30 deg"}, {}):
    print("PROBE chamfer over a fold", k, run(fold + [c("surface.chamfer", a={"body": "A", "point": [5, 5, 5]}, b={"body": "B", "point": [0, -5, 10]}, distance=1, **k)]), flush=True)
lost = g["seam: trim: surface fillet swapped"]; made, a, b = lost[:-1], lost[-1]["params"]["a"], lost[-1]["params"]["b"]
print("PROBE trimmed", run(made), flush=True)
def cut(z):
    m = json.loads(json.dumps(made)); m[9]["params"]["plane"]["origin"][2] = z; m[11 - 1]["params"]["plane"]["origin"][2] = 0
    return m
other = json.loads(json.dumps(made)); other[8]["params"]["bodies"] = ["C", "A"]; other[9]["params"].update(body="C")
for n, m, x, y, size in [("swapped", made, a, b, 2), ("both", made, b, a, 2), ("swapped, radius 1", made, a, b, 1), ("swapped, radius 3", made, a, b, 3), ("swapped, cut at 4", cut(4), a, b, 2),
                         ("C first, swapped", other, a, dict(b, body="C"), 2), ("C first, both", other, dict(b, body="C"), a, 2)]:
    print("PROBE", n, run(m + [c("surface.fillet", a=x, b=y, radius=size)]), flush=True)
print("PROBE swapped g2", run(made + [c("surface.fillet", a=a, b=b, radius=2, type="curvature")]), flush=True)
print("PROBE swapped chamfer", run(made + [c("surface.chamfer", a=a, b=b, distance=2)]), flush=True)

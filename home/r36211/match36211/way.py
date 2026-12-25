"""The way on after a Match keeps a cut, on a branch CLI: match, Edit Face refused as trimmed, Untrim, edit, cut again.
With `probe`, then the same sheets drawn and read back from STEP: the match's result and its warning side by side."""
import itertools, json, os, subprocess, sys, tempfile
CLI = os.path.abspath(sys.argv[1])
T = tempfile.mkdtemp() + "/"
M = {"command": "inspect.measure", "params": {}}

def rect(n, a, b, plane="XY"):
    return [{"command": "sketch.create", "params": {"plane": plane, "name": n}},
            {"command": "sketch.rectangle.two_point", "params": {"p0": a, "p1": b}}, {"command": "sketch.finish", "params": {}}]

def sheet(notches):
    c = rect("S", [0, 0], [20, 20]) + [{"command": "surface.patch", "params": {"sketch": "S", "body_name": "A"}}]
    for k, (a, b) in enumerate(notches):
        c += rect(f"N{k}", a, b) + [{"command": "surface.trim", "params": {"body": "A", "curves": {"sketch": f"N{k}"}, "keep": [10, 10, 0]}}]
    return c

def target(y0, y1, slope):
    if not slope:
        return rect("T", [25, y0], [35, y1]) + [{"command": "surface.patch", "params": {"sketch": "T", "body_name": "Tg"}}]
    return [{"command": "construct.plane.offset", "params": {"base": "XZ", "offset": -y0, "name": "At"}},
            {"command": "sketch.create", "params": {"plane": "At", "name": "T"}}, {"command": "sketch.line", "params": {"points": [[25, 0], [35, -10]]}},
            {"command": "sketch.finish", "params": {}},
            {"command": "surface.extrude", "params": {"sketch": "T", "curves": ["l1"], "distance": y1 - y0, "body_name": "Tg"}}]

def run(commands, *more):
    json.dump({"commands": commands}, open(T + "s.json", "w"))
    p = subprocess.run([CLI, "run", T + "s.json", "--param-check", "strict", "--results", "--allow-errors", *more], capture_output=True, text=True)
    d = json.loads(p.stdout) if p.stdout.strip() else {"error": p.stderr[-300:]}
    return (d, None) if isinstance(d, list) else (d.get("results", []), d.get("error"))

def body(r, name):
    b = next((b for b in r["bodies"] if b["name"] == name), None)
    return b and (round(b["area_mm2"], 4), b["kernel"]["edges"], round(b["bbox"]["max"][2], 4))

match = {"command": "surface.match", "params": {"body": "A", "target": "Tg", "edges": [[25, 10, 0]], "order": "g1"}}
bad = 0
for corner, area in (([4, 4], 484.0), ([9, 3.5], 468.5)):
    base = sheet([([-1, -1], corner)]) + target(0, 20, False) + [match, M]
    edit = lambda b, at: {"command": "surface.edit_face", "params": {"body": b, "face": [15, 10, 0], "moves": [{"at": at, "by": [0, 0, 0.7]}]}}
    r, e = run(base)
    got = e or body(r[-1], "A")
    refusals = [run(base + [edit("A", at)])[1] for at in ([2, 16], [16, 2])]
    whole = [{"command": "surface.untrim", "params": {"face": {"body": "A", "point": [15, 10, 0]}, "outer": True, "body_name": "Whole"}}, M]
    for at in ([2, 16], [16, 2]):
        r, e = run(base + whole + [edit("Whole", at), M, {"command": "surface.trim", "params": {"body": "Whole", "curves": {"sketch": "N0"}, "keep": [15, 10, 0]}}, M])
        if not e:
            break
    way = e or [body(x, "Whole") for x in r if "body_count" in x][1:]
    ok = not e and got[0] == area and got[1] == 6 and all("trimmed" in str(x) or "outside" in str(x) for x in refusals) and way[0][:2] == (500.0, 4) \
        and abs(way[1][2] - 0.2074) < 1e-3 and abs(way[2][2] - 0.2074) < 1e-3 and abs(way[1][0] - way[2][0] - (500 - area)) < 1e-3 and way[2][1] == 6
    bad += not ok
    print("WAY", corner, "ok" if ok else "BAD", got, refusals, way, flush=True)

if sys.argv[2:] != ["probe"]:
    print(bad, "bad ways")
    sys.exit(bool(bad))
cuts = {"c0": ([-1, -1], [4, 4]), "c1": ([-1, 16], [4, 21]), "k0": ([-1, 3], [4, 7]), "k1": ([-1, 12], [4, 16]), "k": ([-1, 8], [4, 12]),
        "l0": ([8, -1], [12, 4]), "l1": ([8, 16], [12, 21]), "m0": ([16, 3], [21, 7]), "m1": ([16, 12], [21, 16]), "n0": ([16, -1], [21, 4]), "n1": ([16, 16], [21, 21])}
differ = 0
for pair in [(k,) for k in cuts] + list(itertools.combinations(cuts, 2)):
    drawn = sheet([cuts[k] for k in pair])
    json.dump({"commands": drawn}, open(T + "d.json", "w"))
    p = subprocess.run([CLI, "run", T + "d.json", "--out", T + "d.step", "--quiet"], capture_output=True, text=True)
    if p.returncode:
        print("no sheet", pair, p.stderr[-200:]); continue
    for y0, y1, slope in ((0, 20, False), (5, 15, False), (0, 14, False), (5, 15, True)):
        said = []
        for how in ("drawn", "step"):
            r, e = run((drawn if how == "drawn" else []) + target(y0, y1, slope) + [{**match, "params": {**match["params"], "edges": [[25, (y0 + y1) / 2, 0]]}}, M],
                       *(["--in", T + "d.step"] if how == "step" else []))
            said.append(str(e.get("error") if isinstance(e, dict) else e) if e else (body(r[-1], "A"), r[-2]["warning"]))
        same = said[0] == said[1]
        differ += not same
        print("same  " if same else "DIFFER", "+".join(pair), (y0, y1, "slope" if slope else "flat"), said[0] if same else said, flush=True)
print(differ, "differ between drawn and STEP;", bad, "bad ways")
sys.exit(bool(bad))

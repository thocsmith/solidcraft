# orders24.py OLD NEW [strict|waits]: four flat sheets that meet in one corner, trimmed by one another with Extend and stitched, in each of the
# 24 orders, for a leaning sheet that ends before the base does and one that goes as far. Exit 1 if NEW refuses, or leaves in
# more than one body, an order that OLD makes one body of, if an area is off by more than 1e-3, if a warning is not the one by hand, or if OLD
# never builds one. With `strict` (a NEW with the stitch of #40523) also if NEW doesn't make one body of every order.
import itertools, json, math, os, subprocess, sys, tempfile
old, new = (os.path.abspath(os.path.expanduser(p)) for p in sys.argv[1:3])
os.chdir(tempfile.mkdtemp(prefix="orders24"))
t = math.radians(20)
s, c = math.sin(t), math.cos(t)
def patch(name, o, x, y, size):
    k = name + " sketch"
    return [{"command": "sketch.create", "params": {"plane": {"origin": o, "x_dir": x, "y_dir": y}, "name": k}},
            {"command": "sketch.rectangle.two_point", "params": {"p0": [0, 0], "p1": size}}, {"command": "sketch.finish", "params": {}},
            {"command": "surface.patch", "params": {"sketch": k, "body_name": name}}]
def draw(long):
    return (patch("Base", [-30, -30, 0], [1, 0, 0], [0, 1, 0], [60, 60]) + patch("Wall", [-12, -12, 3], [1, 0, 0], [0, 0, 1], [50, 12])
            + patch("Lean", [-32, -12 + 3 * s, 3 * c], [1, 0, 0], [0, s, c], [long, 12]) + patch("End", [-12, -12, -5], [0, 1, 0], [0, 0, 1], [20, 12]))
at = {"Base": [-4, 1, 0], "Wall": [9, -12, 11], "Lean": [-3, -12 + 12 * s, 12 * c], "End": [-12, -4, 3]}
def run(cli, long, order, tag):
    trim = {"body": order[0], "keep": at[order[0]], "with": list(order[1:]), "keep_with": [at[n] for n in order[1:]], "extend": True, "stitch": True}
    cmds = draw(long) + [{"command": "surface.trim", "params": trim}, {"command": "inspect.measure", "params": {}}]
    json.dump({"commands": cmds}, open(tag + ".json", "w"))
    p = subprocess.run([cli, "run", tag + ".json", "--param-check", "strict", "--results", "--json-out", tag + ".out.json"], capture_output=True, text=True, timeout=600)
    r = json.load(open(tag + ".out.json")) if os.path.exists(tag + ".out.json") else {}
    if p.returncode:
        e = r.get("error") if isinstance(r, dict) else None
        return "refused", (e.get("error") if isinstance(e, dict) else e) or p.stderr[-300:]
    rows = [q.get("result", q) for q in (r if isinstance(r, list) else r["results"])]
    return "built", [round(b.get("area_mm2") or 0, 4) for b in rows[-1]["bodies"]], str(rows[-2].get("warning") or rows[-2].get("warnings") or "")
strict = sys.argv[3:] == ["strict"]
# The lower edge of Wall runs from x = -12 to 38, the base ends at x = 30.
note = "extended `Wall` runs 8 mm past the side of `Base` at [30, -12, 0]: its edge there is left open"
bad = 0
for long, lean in ((50, 450), (62, 630)):
    want = 1764 + 750 + lean + 140 - 24.5 * s / c
    n = {}
    for i, order in enumerate(itertools.permutations(at)):
        a, b = (run(cli, long, order, f"{k}{long}_{i}") for k, cli in (("o", old), ("n", new)))
        one = lambda r: r[0] == "built" and len(r[1]) == 1
        right = lambda r: one(r) and abs(r[1][0] - want) < 1e-3
        word = lambda r: "right" if right(r) else "one body, wrong area" if one(r) else "several bodies" if r[0] == "built" else "refused"
        k = f"old {word(a)}, new {word(b)}"
        n[k] = n.get(k, 0) + 1
        miss = one(a) and not one(b) or one(b) and not right(b)
        miss = miss or strict and not right(b) or b[0] == "built" and b[2] != note
        bad += miss
        print("MISS" if miss else "    ", long, " ".join(order), "|", word(a), a[1:], "|", word(b), b[1:], flush=True)
    print(f"Lean {long}, one body of {want:.4f} wanted:", n, flush=True)
    if not any(k.startswith("old right") or k.startswith("old one") for k in n):
        print("the old CLI makes one body in no order: nothing was compared"); bad += 1
sys.exit(1 if bad else 0)

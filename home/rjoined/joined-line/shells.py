# python3 shells.py CLI [cases.json]: the record's [shells, faces, vertices] of the last body of each case that has `kernel` (null: not checked)
# (verify.py does not read them), and `area` or `areas`; a case with neither has to build. Exit 1 where one differs.
import json, os, subprocess, sys, tempfile
cli = sys.argv[1]
path = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "cases.json")
bad = 0
for c in json.load(open(path))["cases"]:
    w = c.get("want", {}); want = w.get("kernel") or [None]*3; near = lambda a, b: abs(a - b) <= 1e-5*abs(b)
    with tempfile.TemporaryDirectory() as d:
        script, out = os.path.join(d, "s.json"), os.path.join(d, "o.json")
        json.dump({"commands": c["commands"] + [{"command": "inspect.measure", "params": {}}]}, open(script, "w"))
        p = subprocess.run([cli, "run", script, "--param-check", "strict", "--results", "--json-out", out], capture_output=True, text=True)
        try: r = json.load(open(out))
        except Exception: r = {"error": p.stderr[-200:]}
    r = r if isinstance(r, list) else ([] if r.get("error") else r["results"])
    if p.returncode or not r: got = "refused: " + p.stderr.strip()[-120:]
    else: k = r[-1]["bodies"][-1]["kernel"]; got = [k["shells"], k["faces"], k["vertices"]]
    same = isinstance(got, list) and all(x is None or g == x for g, x in zip(got, want))
    if same and (w.get("area") or w.get("areas")):
        has = {b["name"]: b["area_mm2"] or 0 for b in r[-1]["bodies"]}; got.append({k: round(v, 3) for k, v in has.items()})
        same = near(sum(has.values()), w["area"]) if w.get("area") else all(near(has.get(k, 0), v) for k, v in w["areas"].items())
        want = want + [w.get("area") or w["areas"]]
    bad += not same
    print("ok " if same else "BAD", c["name"], "| kernel", got, "| wanted", want, "| 0.72.0", c.get("today"))
sys.exit(bad > 0)

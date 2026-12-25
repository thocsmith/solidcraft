"""run.py CLI: each script's area, bodies and shells/faces/vertices against the values by hand."""
import json, os, subprocess, sys
bad = 0
for c in json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "cases.json"))):
    json.dump({"commands": c["commands"] + [{"command": "inspect.measure", "params": {}}]}, open("/tmp/s.json", "w"))
    p = subprocess.run([sys.argv[1], "run", "/tmp/s.json", "--param-check", "strict", "--results", "--json-out", "/tmp/o.json"], capture_output=True, text=True)
    if p.returncode:
        bad += 1; print("FAILED", c["name"], " ".join(p.stderr.split())[:400]); continue
    b = json.load(open("/tmp/o.json"))[-1]["bodies"]; w = c["want"]
    area = sum(x["area_mm2"] for x in b); k = [sum(x["kernel"][q] for x in b) for q in ("shells", "faces", "vertices")]
    ok = abs(area - w["area"]) <= c["tol"] * w["area"] and len(b) == w["bodies"] and all(n is None or m == n for m, n in zip(k, w.get("kernel") or []))
    bad += not ok; print("ok" if ok else "FAILED", c["name"], area, len(b), k, "by hand", w)
sys.exit(bad > 0)

# python3 cigrid.py CLI grid.json.gz [workers [filter]]: each case on CLI beside what 0.73.0 made of it.
# LOST: 0.73.0 builds, CLI refuses. AREA: another area, or another number of faces. NEW: only CLI builds. Exit 1 on LOST.
import collections, gzip, json, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
cli, path = sys.argv[1:3]; workers = int(sys.argv[3]) if len(sys.argv) > 3 else 3; only = sys.argv[4] if len(sys.argv) > 4 else ""
def run(case):
    with tempfile.TemporaryDirectory() as d:
        s, o = d + "/s.json", d + "/o.json"
        json.dump({"commands": case["commands"] + [{"command": "inspect.measure", "params": {}}]}, open(s, "w"))
        try: p = subprocess.run([cli, "run", s, "--param-check", "strict", "--results", "--json-out", o], capture_output=True, text=True, timeout=400)
        except subprocess.TimeoutExpired: return "REFUSED timeout"
        try: r = json.load(open(o))
        except Exception: r = {"error": p.stderr[-300:]}
        r = r if isinstance(r, list) else ([] if r.get("error") else r["results"])
        if p.returncode or not r: return "REFUSED " + " ".join(p.stderr.split())[-300:]
        return {b["name"]: [b["kernel"][k] for k in ("shells", "faces", "edges", "vertices")] + [b["area_mm2"] or 0] for b in r[-1]["bodies"]}
def parse(t):
    out = {}
    for part in t.split(" | "):
        name, rest = part.split(":", 1); f = rest.split(); out[name] = [int(x[:-1]) for x in f[:4]] + [float(f[4])]
    return out
cases = [c for c in json.load(gzip.open(path, "rt")) if only in c["name"]]
count = collections.Counter(); lost = 0
with ThreadPoolExecutor(workers) as ex:
    for c, now in zip(cases, ex.map(run, cases)):
        was = c["was"]; built, builds = not was.startswith("REFUSED"), not isinstance(now, str)
        if built and not builds: kind = "LOST"
        elif builds and not built: kind = "NEW"
        elif not built: kind = "refused by both"
        else:
            old = parse(was); same = old.keys() == now.keys() and all(abs(old[k][4] - now[k][4]) <= 2e-5 * max(1, old[k][4]) and old[k][1] == now[k][1] for k in old)
            kind = "AREA" if not same else ("same" if all(old[k][:4] == now[k][:4] for k in old) else "joined")
        count[kind] += 1; lost += kind == "LOST"
        if kind in ("LOST", "NEW", "AREA"): print(kind, c["name"], "| 0.73.0:", was[:170], "| now:", str(now)[:300], flush=True)
print(dict(count)); sys.exit(lost > 0)

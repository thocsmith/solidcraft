"""read.py CLI CASES.json OUT.json : runs each case, and says for every built one which edges of the sheet lie neither on the
old outline, nor on the target, nor at an end of a picked side (a far edge left off the target)."""
import sys, json, math, subprocess, tempfile, os, concurrent.futures as cf
cli, src, dst = sys.argv[1:4]; TOL = 2e-3
def on(p, a, b, ends=True):
    d = [b[0]-a[0], b[1]-a[1]]; l = math.hypot(*d); t = ((p[0]-a[0])*d[0]+(p[1]-a[1])*d[1])/l/l
    if ends: t = min(1, max(0, t))
    return math.hypot(p[0]-a[0]-t*d[0], p[1]-a[1]-t*d[1])
def one(c):
    doc = {"commands": c["commands"] + [{"command": "inspect.measure", "params": {}}, {"command": "model.edges", "params": {"body": "S"}}]}
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f: json.dump(doc, f)
    try: p = subprocess.run([cli, "run", f.name, "--param-check", "strict", "--results"], capture_output=True, text=True, timeout=300)
    except subprocess.TimeoutExpired: return c["name"], dict(state="hang")
    finally: os.unlink(f.name)
    try: j = json.loads(p.stdout)
    except Exception: return c["name"], dict(state="refused", why=p.stderr.strip()[-200:])
    if isinstance(j, dict) and j.get("error"): return c["name"], dict(state="refused", why=str(j["error"].get("error", j["error"]))[:200])
    j = j if isinstance(j, list) else j["results"]; e = j[-1]; e = e.get("edges", e) if isinstance(e, dict) else e
    q = c["probe"]; P = q["P"]; n = len(P); a, b = q["line"]; bad = []
    feet = [P[k] for i in q["sides"] for k in (i, (i+1) % n)]
    for x in e:
        s, t = x["start"][:2], x["end"][:2]; pts = [[s[i]+(t[i]-s[i])*k for i in (0, 1)] for k in (.01, .25, .5, .75, .99)]
        if any(min(on(p, P[i], P[(i+1) % n]) for i in range(n)) < TOL for p in pts): continue
        if all(on(p, a, b, False) < TOL for p in pts): continue
        if q["kind"] != "trim" and any(math.dist(s, f) < TOL or math.dist(t, f) < TOL for f in feet): continue
        bad.append([[round(v, 4) for v in s], [round(v, 4) for v in t], round(max(on(p, a, b, False) for p in pts), 4)])
    ar = [r.get("area_mm2") for r in j[-2].get("bodies", []) if r.get("name") == "S" or r.get("body") == "S"] if isinstance(j[-2], dict) else []
    return c["name"], dict(state="built", bad=bad, area=ar, edges=len(e), warn=str(j[-3].get("warning", ""))[:160] if isinstance(j[-3], dict) else "")
cs = json.load(open(src))["cases"]
with cf.ThreadPoolExecutor(int(os.environ.get("JOBS", "6"))) as ex: r = dict(ex.map(one, cs))
json.dump(r, open(dst, "w"), indent=0)
b = [k for k in r if r[k]["state"] == "built"]; print("built", len(b), "refused", sum(v["state"] == "refused" for v in r.values()), "hang", [k for k in r if r[k]["state"] == "hang"])
for k in b:
    if r[k]["bad"]: print("OFF TARGET", k, r[k]["bad"][:3])

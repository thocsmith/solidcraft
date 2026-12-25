"""rv2.py BUNDLE [CLI]: the lists of the second review with the CLI just built, against 0.71.0's areas and those by hand.
Exit 1 if one that has a value misses it or is refused, or the same list differs with its order."""
import json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
B = json.load(open(sys.argv[1])); D = tempfile.mkdtemp()
C = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else os.environ["CARGO_TARGET_DIR"] + "/debug/solidcraft-cli"
def find(v, out):
    if isinstance(v, dict):
        if "bodies" in v and "body_count" in v: out.append({b["name"]: abs(b.get("area_mm2") or 0) for b in v["bodies"]})
        else: [find(x, out) for x in v.values()]
    elif isinstance(v, list): [find(x, out) for x in v]
    return out
def one(a):
    i, (n, b) = a; f = "%s/%d.json" % (D, i); json.dump({"commands": b["commands"]}, open(f, "w"))
    try: r = subprocess.run([C, "run", f, "--param-check", "strict", "--results"], capture_output=True, text=True, timeout=300, cwd=D)
    except subprocess.TimeoutExpired: return n, None, "timeout"
    if r.returncode: return n, None, (re.findall(r"^error: (.*)$", r.stderr, re.M) or [r.stderr[-200:]])[-1]
    got = find(json.loads(r.stdout), []); return n, got[-1] if got else None, " ".join(re.findall(r'"warning": "(.*?)"', r.stdout))[:200]
def misses(got, want, k):
    near = lambda g, w: w[0]*k*k <= g <= w[1]*k*k if isinstance(w, list) else abs(g - w) <= 1e-6*abs(w) + 1e-4*k*k + 2e-6
    if isinstance(want, list): return "" if len(got) == len(want) and all(near(g, w) for g, w in zip(sorted(got.values()), sorted(want))) else "wants %s" % want
    return ", ".join("%s wants %s" % (n, w) for n, w in want.items() if n not in got or not near(got[n], w))
with ThreadPoolExecutor(6) as e: R = list(e.map(one, enumerate(B.items())))
bad, groups = 0, {}
for n, got, said in R:
    b = B[n]; m = re.fullmatch(r"(bent|flat) [BHS] [BHS] [BHS] (True|False)", n)
    if m: groups.setdefault(m.groups(), []).append(None if got is None else {k: round(v, 4) for k, v in got.items()})
    show = None if got is None else {k: round(v, 6) for k, v in got.items()}
    if b["want"] is None: print("SHOWN", n, show, said); continue
    why = "refused: " + said if got is None else misses(got, b["want"], b["k"])
    if why: bad += 1; print("BAD", n, "(%s)" % b["src"], show, why)
    elif said: print("warns", n, said)
for g, v in groups.items():
    if any(x != v[0] for x in v): bad += 1; print("BAD order", *g, v)
print(len(R), "lists,", bad, "bad"); sys.exit(1 if bad else 0)

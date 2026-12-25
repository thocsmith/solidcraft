"""rv3.py BUNDLE [CLI] [-v]: the lists of the third review, each in every order of its list (24 at most): refused, off its area, or another
area or warning in another order is bad. Areas in the bundle are worked out from the splines, not by a CAD (rv3/mk.py)."""
import itertools, json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
A = [a for a in sys.argv[1:] if a != "-v"]; V = "-v" in sys.argv
B = json.load(open(A[0])); D = tempfile.mkdtemp()
C = os.path.abspath(A[1]) if len(A) > 1 else os.environ["CARGO_TARGET_DIR"] + "/debug/solidcraft-cli"
def find(v, out):
    if isinstance(v, dict):
        if "bodies" in v and "body_count" in v: out.append({b["name"]: abs(b.get("area_mm2") or 0) for b in v["bodies"]})
        else: [find(x, out) for x in v.values()]
    elif isinstance(v, list): [find(x, out) for x in v]
    return out
def one(j):
    n, i, order = j; b = B[n]; T = [b["trim"][k] for k in order]; f = "%s/%s-%d.json" % (D, re.sub(r"\W", "_", n), i)
    cut = dict(body=T[0][0], keep=T[0][1], extend=b["extend"], stitch=False); cut["with"] = [t[0] for t in T[1:]]; cut["keep_with"] = [t[1] for t in T[1:]]
    json.dump({"commands": b["commands"] + [dict(command="surface.trim", params=cut), dict(command="inspect.measure", params={})]}, open(f, "w"))
    try: r = subprocess.run([C, "run", f, "--param-check", "strict", "--results"], capture_output=True, text=True, timeout=300, cwd=D)
    except subprocess.TimeoutExpired: return n, None, "timeout"
    finally: os.remove(f)
    if r.returncode: return n, None, (re.findall(r"^error: (.*)$", r.stderr, re.M) or [r.stderr[-200:]])[-1]
    return n, find(json.loads(r.stdout), [])[-1], " ".join(sorted(re.findall(r'"warning": "(.*?)"', r.stdout)))
jobs = [(n, i, o) for n, b in B.items() for i, o in enumerate(itertools.islice(itertools.permutations(range(len(b["trim"]))), 24))]
with ThreadPoolExecutor(6) as e: R = list(e.map(one, jobs))
by, bad = {}, 0
for n, got, said in R: by.setdefault(n, []).append((got, said))
for n, all_ in by.items():
    b = B[n]; near = 1e-6 * b["k"] ** 2 * 100 + 2e-6; why = []
    refused = [s for g, s in all_ if g is None]; built = [g for g, _ in all_ if g is not None]
    if refused: why.append("refused in %d of %d: %s" % (len(refused), len(all_), refused[0][:300]))
    if any(abs(g[k] - built[0][k]) > near + 1e-6 * g[k] for g in built for k in g): why.append("by order: %s" % sorted({tuple(round(g[k], 4) for k in sorted(g)) for g in built}))
    if len({bool(s) for g, s in all_ if g is not None}) > 1: why.append("a warning in some orders only")
    for k, w in (b["want"] or {}).items():
        for g in built[:1]:
            lo, hi = w if isinstance(w, list) else (w - near - 1e-6 * w, w + near + 1e-6 * w)
            if not lo <= g[k] <= hi: why.append("%s %.6f, not %s" % (k, g[k], w))
    if why: bad += 1; print("BAD", n, "; ".join(why))
    if V: print("  ", n, built[:1], sorted({s[:300] for g, s in all_ if g is not None and s}))
print(len(by), "lists in", len(R), "orders,", bad, "bad"); sys.exit(1 if bad else 0)

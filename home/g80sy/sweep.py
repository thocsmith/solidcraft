"""sweep.py CLI OUT [WANT]: the areas a CLI gives for picks.json's extensions. With WANT: every case the release that made it
builds must come out the same; what is refused there and builds now is counted."""
import concurrent.futures as cf, json, os, re, subprocess, sys, tempfile
cli, out = os.path.abspath(os.path.expanduser(sys.argv[1])), os.path.expanduser(sys.argv[2])
cases = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "picks.json")))["cases"]
def one(c):
    with tempfile.TemporaryDirectory() as t:
        json.dump({"commands": c["commands"] + [{"command": "inspect.measure", "params": {}}]}, open(t + "/c.json", "w"))
        r = subprocess.run([cli, "run", t + "/c.json", "--quiet", "--results"], capture_output=True, text=True)
    a = [float(x) for x in re.findall(r'"area_mm2": ([0-9.]+)', r.stdout)]
    return a if r.returncode == 0 and a else None
with cf.ThreadPoolExecutor(os.cpu_count()) as p:
    got = list(p.map(one, cases))
json.dump(got, open(out, "w"))
print(f"{len(got)} cases, {sum(g is not None for g in got)} built")
if len(sys.argv) > 3:
    want = json.load(open(os.path.expanduser(sys.argv[3])))
    same = lambda a, b: len(a) == len(b) and all(abs(x - y) <= 1e-6 * max(y, 1) for x, y in zip(a, b))
    bad = [(c["name"], w, g) for c, w, g in zip(cases, want, got) if w is not None and (g is None or not same(g, w))]
    for b in bad[:60]:
        print(*b)
    print(f"{len(bad)} other than the release's, {sum(w is None and g is not None for w, g in zip(want, got))} built that it refuses")
    sys.exit(bool(bad))

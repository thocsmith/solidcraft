"""Designs a release saved with two or three edges extended: opened by this build, their extension's distance edited and
set back, and set to 0.7 of it. Each area must be the one the release that saved the design gives for the same edits."""
import concurrent.futures as cf, json, os, re, subprocess, sys
cli, home = os.path.abspath(sys.argv[1]), os.path.expanduser("~/saved")
def area(name, edits):
    f = f"{home}/{name}-{len(edits)}-{edits[-1] if edits else 0}.json"
    cmds = [{"command": "timeline.edit", "params": {"feature": "Grow", "set": {"distance": d}}} for d in edits]
    json.dump({"commands": cmds + [{"command": "inspect.measure", "params": {}}]}, open(f, "w"))
    r = subprocess.run([cli, "run", f, "--in", f"{home}/{name}.sc", "--quiet", "--results"], capture_output=True, text=True)
    a = re.findall(r'"area_mm2": ([0-9.]+)', r.stdout)
    return float(a[0]) if a and r.returncode == 0 else (r.stdout + r.stderr)[-200:]
def one(row):
    name, d, back, e, other, saved, _ = row
    bad = []
    for what, edits, want in (("opened", [], saved), ("set back", [d / 2, d], back), ("edited", [d / 2, e], other)):
        if want is None:
            continue  # the release refuses this one
        got = area(name, edits)
        if not isinstance(got, float) or abs(got - want) > 1e-6 * want:
            bad.append(f"{name} {what}: {got}, not {want}")
    return bad
rows = json.load(open(home + "/want.json"))
with cf.ThreadPoolExecutor(os.cpu_count()) as pool:
    bad = [b for r in pool.map(one, rows) for b in r]
print("\n".join(bad)); print(f"{len(rows)} designs, {len(bad)} results other than the release's")
sys.exit(bool(bad))

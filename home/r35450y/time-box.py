"""Times surface.offset_curve on the rounded box, along the face and straight.
python3 -I time-box.py <solidcraft-cli> [runs]   (needs a CLI built from #35450's head; read-only)"""
import json, os, statistics, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
cli, runs = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 5
print(subprocess.run([cli, "--version"], capture_output=True, text=True).stdout.strip())
for name in ("surface", "straight"):
    ms = []
    for _ in range(runs):
        r = subprocess.run([cli, "run", os.path.join(here, f"box-{name}.json"), "--timings", "--param-check", "strict", "--results", "--quiet"], capture_output=True, text=True)
        if r.returncode:
            print(name, "FAILED", (r.stderr or r.stdout).strip()[-600:]); break
        d = json.loads(r.stdout[r.stdout.index("{"):])
        ms.append(next(t["ms"] for t in d["timings"] if t["command"] == "surface.offset_curve"))
    else:
        print(f"{name}: median {statistics.median(ms):.0f} ms, min {min(ms):.0f}, max {max(ms):.0f} over {runs} runs")
        print("   reply:", json.dumps([x for x in d.get("results", []) if "offset" in json.dumps(x)][-1:])[:600])

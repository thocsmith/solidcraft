"""check.py CLI CASES: runs each case. It fails where 0.74.0 builds and CLI refuses, where a case that must build is
refused, or where an area is off 0.74.0's or the value by hand by more than the body's tolerance along the moved edge."""
import json, subprocess, sys, tempfile, os
cli, cases = sys.argv[1], json.load(open(sys.argv[2])); bad = 0
for c in cases:
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f: json.dump({"commands": c["commands"]}, f)
    r = subprocess.run([cli, "run", f.name, "--results", "--param-check", "strict"], capture_output=True, text=True); os.unlink(f.name)
    area = why = None
    if r.returncode: why = r.stderr.strip().splitlines()[-1][:230] if r.stderr.strip() else "no message"
    else:
        last = json.loads(r.stdout); last = (last["results"] if isinstance(last, dict) else last)[-1]
        area = next(b["area_mm2"] for b in last["bodies"] if b["name"] == "T")
    off = 2 * 1.7e-5 * c["length"]
    wrong = []
    if area is None and (c["old"] is not None or c["must"]): wrong.append("REFUSED" + (", 0.74.0 builds it" if c["old"] is not None else ""))
    if area is not None and c["old"] is not None and abs(area - c["old"]) > off: wrong.append(f"0.74.0 has {c['old']}")
    if area is not None and c["hand"] is not None and abs(area - c["hand"]) > off: wrong.append(f"by hand {c['hand']}")
    bad += bool(wrong); print("BAD " if wrong else "ok  ", c["name"], "|", area if area is not None else why, "|", "; ".join(wrong), flush=True)
print(f"{len(cases)} cases, {bad} bad"); sys.exit(bool(bad))

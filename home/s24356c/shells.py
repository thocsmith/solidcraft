# python3 shells.py CLI [cases.json]: the shell count of the last-made body of each case that has `shells`
# (verify.py does not read shell counts). Exit 1 where one differs.
import json, os, subprocess, sys, tempfile
cli = sys.argv[1]
path = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "cases.json")
bad = 0
for c in json.load(open(path))["cases"]:
    want = c["want"].get("shells")
    if want is None: continue
    with tempfile.TemporaryDirectory() as d:
        script, out = os.path.join(d, "s.json"), os.path.join(d, "o.json")
        json.dump({"commands": c["commands"] + [{"command": "inspect.measure", "params": {}}]}, open(script, "w"))
        p = subprocess.run([cli, "run", script, "--param-check", "strict", "--results", "--json-out", out], capture_output=True, text=True)
        try: r = json.load(open(out))
        except Exception: r = {"error": p.stderr[-200:]}
    r = r if isinstance(r, list) else ([] if r.get("error") else r["results"])
    if p.returncode or not r: got = "refused: " + p.stderr.strip()[-120:]
    else: got = r[-1]["bodies"][-1]["kernel"]["shells"]
    bad += got != want
    print("ok " if got == want else "BAD", c["name"], "| shells", got, "| wanted", want, "| 0.72.0", c.get("today"))
sys.exit(bad > 0)

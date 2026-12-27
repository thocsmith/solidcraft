"""saved.py CLI: two designs saved by the SolidCraft 0.74.0 release, opened, and rebuilt after an earlier step was changed (H, from 0 to 1 mm)."""
import json, os, subprocess, sys, tempfile
cli, here = sys.argv[1], os.path.dirname(os.path.abspath(__file__))
def run(name, cmds=(), extra=()):
    with tempfile.TemporaryDirectory() as d:
        json.dump({"commands": [{"command": n, "params": p} for n, p in cmds] + [{"command": "inspect.measure", "params": {}}]}, open(d + "/s.json", "w"))
        p = subprocess.run([cli, "run", d + "/s.json", "--in", f"{here}/{name}-0.74.0.sc", "--allow-errors", "--results", "--json-out", d + "/o.json", *extra], capture_output=True, text=True, timeout=600)
        try: r = json.load(open(d + "/o.json"))
        except Exception: r = {}
        r = r if isinstance(r, list) else r.get("results", [])
        last = r[-1] if r else {}
        return [(b["name"], b["kernel"]["shells"], round(b["area_mm2"] or 0, 3), round(b.get("volume_mm3") or 0, 3)) for b in last.get("bodies", [])], "| exit", p.returncode, "| said:", " ".join(p.stderr.replace(d, "").split())[-900:]
for name in ("sheet", "weld"):
    print("SAVED", name, "opened:", *run(name), flush=True)
    print("SAVED", name, "H = 1 mm:", *run(name, [("parameters.change", {"name": "H", "expression": "1 mm"})]), flush=True)
print("SAVED sheet, its edge at Touch:", *run("sheet", [("surface.tspline.edge_order", {"feature": "Sheet", "side": "t0", "edge": [0, 0, 10], "order": "g0"})]), flush=True)
print("SAVED weld not made into bodies, to bodies:", *run("symbol", [("weld.to_bodies", {})]), flush=True)

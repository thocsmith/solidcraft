"""What looking for open gaps costs. 40 corners of three flat sheets (120 in all), each corner left 3 open, one
Stitch of all of them, told to stay open (nothing is looked for) and not (the gaps are named). Usage: time.py CLI"""
import json, subprocess, sys
def rect(name, o, x, y, a, b):
    return [{"command": "sketch.create", "params": {"name": "S" + name, "plane": {"origin": o, "x_dir": x, "y_dir": y}}},
            {"command": "sketch.rectangle.two_point", "params": {"p0": [0, 0], "p1": [a, b]}}, {"command": "sketch.finish", "params": {}},
            {"command": "surface.patch", "params": {"sketch": "S" + name, "body_name": name}}]
def cmds(allow, pitch):
    out, names = [], []
    for i in range(40):
        x, y = pitch * (i % 8), pitch * (i // 8)
        out += rect(f"B{i}", [x, y, 0], [1, 0, 0], [0, 1, 0], 40, 40)
        out += rect(f"P{i}", [x + 3, y, 0], [1, 0, 0], [0, 0, 1], 37, 20)
        out += rect(f"Q{i}", [x, y + 40, 0], [0, -1, 0], [0, 0, 1], 37, 20)
        names += [f"B{i}", f"P{i}", f"Q{i}"]
    return out + [{"command": "surface.stitch", "params": {"bodies": names, "allow_open": allow}}]
def rows():   # 120 flat sheets 100 x 20 side by side, 5 apart: every side has some 80 neighbours within a slot's reach of its box
    out, names = [], []
    for i in range(120):
        out += rect(f"R{i}", [0, 5 * i, 0], [1, 0, 0], [0, 0, 1], 100, 20)
        names.append(f"R{i}")
    return out, names
def stitch_rows(allow):
    out, names = rows()
    return out + rect("B", [-10, -10, 0], [1, 0, 0], [0, 1, 0], 120, 620) + [{"command": "surface.stitch", "params": {"bodies": ["B"] + names, "allow_open": allow}}]
def chain(extend):   # a base and 30 sheets, each trimmed to it and sewn in turn; the time of all 30 Trims
    out = rect("B", [0, -10, 0], [1, 0, 0], [0, 1, 0], 100, 620)
    for i in range(30):
        out += rect(f"R{i}", [0, 10 * i, 0], [1, 0, 0], [0, 0, 1], 100, 20)
        out.append({"command": "surface.trim", "params": {"body": "B", "with": f"R{i}", "keep": [50, 600, 0], "keep_with": [50, 10 * i, 10], "extend": extend, "stitch": True}})
    return out
def run(what, commands, last=1):
    p = subprocess.run([sys.argv[1], "run", "-", "--results", "--timings"], input=json.dumps({"commands": commands}), capture_output=True, text=True)
    r = json.loads(p.stdout)
    if isinstance(r, dict) and r.get("error"):
        print(what, "ERROR", str(r["error"])[:300], flush=True)
        return
    t = [x.get("ms") for x in r.get("timings", [])] if isinstance(r, dict) else []
    res = r["results"] if isinstance(r, dict) and "results" in r else r
    end = res[-1] if isinstance(res, list) else res
    if last > 1:   # the Trims only
        t = [m for m, c in zip(t, commands) if c["command"] == "surface.trim"]
    print(what, "ms", round(sum(t[-last:]), 1) if t else None, "warning", (end.get("warning") or "")[:420], flush=True)
for pitch in (60.0, 41.0):   # apart, and close enough that every sheet has neighbours within its own length
    for allow in (True, False, True, False):
        run(f"corners, pitch {pitch}, allow_open {allow}", cmds(allow, pitch))
for allow in (True, False, True, False):
    run(f"120 sheets in a row, allow_open {allow}", stitch_rows(allow))
for extend in (False, True, False, True):   # Extend also makes the Trim itself extend: compare with the same row of the old CLI
    run(f"30 Trims in turn, extend {extend}", chain(extend), 30)

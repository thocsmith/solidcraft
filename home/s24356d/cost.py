"""What a stitched Trim and a Stitch cost with many free edges, by the 0.73.0 release CLI and by the CLI given, on one
machine. The two are built with different settings, so each case comes with one the branch does not change (the same
Trim without sewing, the same Stitch told to stay open): compare "changed / unchanged" of one CLI with the other's.
Usage: cost.py CLI [divide]"""
import hashlib, io, json, os, subprocess, sys, tarfile, urllib.request
NAME = "solidcraft-cli-0.73.0-linux-x86_64.tar.gz"
def released():
    base = "https://github.com/tangency-labs/solidcraft/releases/download/v0.73.0/"
    data = urllib.request.urlopen(base + NAME).read()
    assert hashlib.sha256(data).hexdigest() == SHA, "not the released file"
    to = os.path.expanduser("~/release-0.73.0"); os.makedirs(to, exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(data)) as t: t.extractall(to, filter="data")
    return next(os.path.join(d, f) for d, _, fs in os.walk(to) for f in fs if f == "solidcraft-cli")
SHA = "7ac0b38256450bc4579180b43885e1dad7d8a4d64adb0f0e459bbb84c2e9e168"
def sheet(name, o, x, y, points):
    return [{"command": "sketch.create", "params": {"name": "S" + name, "plane": {"origin": o, "x_dir": x, "y_dir": y}}},
            {"command": "sketch.line", "params": {"points": points, "closed": True}}, {"command": "sketch.finish", "params": {}},
            {"command": "surface.patch", "params": {"sketch": "S" + name, "body_name": name}}]
def rect(name, o, x, y, a, b): return sheet(name, o, x, y, [[0, 0], [a, 0], [a, b], [0, b]])
X, Y, Z = [1, 0, 0], [0, 1, 0], [0, 0, 1]
def comb(teeth):   # one side of the sheet in teeth 2 wide, 2 apart: 4 edges a tooth
    top = [p for i in range(teeth) for x in [4 * i] for p in ([x, 100], [x, 110], [x + 2, 110], [x + 2, 100])]
    return [[0, 0]] + top + [[4 * teeth, 100], [4 * teeth, 0]]
def trim(teeth, stitch):   # a wall that crosses it and reaches 10 past both its sides: the side that runs on is named
    w = 4 * teeth
    return (sheet("Base", [0, 0, 0], X, Y, comb(teeth)) + rect("Wall", [-10, 50, -5], X, Z, w + 20, 35)
            + [{"command": "surface.trim", "params": {"body": "Base", "with": "Wall", "keep": [5, 90, 0], "keep_with": [5, 50, 20], "extend": False, "stitch": stitch}}])
def ribs(n, **params):   # a floor under n walls that end 20 inside its sides
    out, names = rect("Floor", [0, 0, 0], X, Y, 400, 10 * n + 10), ["Floor"]
    for i in range(n):
        out += rect(f"R{i}", [20, 10 * i + 10, 0], X, Z, 360, 20); names.append(f"R{i}")
    return out + [{"command": "surface.stitch", "params": {"bodies": names, **params}}]
def least(cli, commands, times=3):
    found, said = [], ""
    for _ in range(times):
        try: p = subprocess.run([cli, "run", "-", "--results", "--timings"], input=json.dumps({"commands": commands}), capture_output=True, text=True, timeout=1500)
        except subprocess.TimeoutExpired: return None, "over 1500 s"
        try: r = json.loads(p.stdout)
        except ValueError: return None, (p.stdout + p.stderr)[-300:]
        if r.get("error"): return None, str(r["error"])[:300]
        found.append(r["timings"][-1]["ms"]); said = r["results"][-1].get("warning") or ""
        if found[-1] > 60000: break
    return min(found), said
new = sys.argv[1]
clis = [("0.73.0", released()), ("branch", new)]
for teeth in (25, 75, 150):
    for who, cli in clis:
        (a, _), (b, said) = least(cli, trim(teeth, False)), least(cli, trim(teeth, True))
        print(f"Trim of a sheet of {4 * teeth + 3} edges, {who}: cut only {a} ms, stitched {b} ms, ratio {b / a if a and b else None}; {said[:160]}", flush=True)
for n in (25, 50, 100):
    for who, cli in clis:
        (a, _), (b, said) = least(cli, ribs(n, allow_open=True)), least(cli, ribs(n))
        print(f"Stitch of a floor and {n} walls, {who}: told to stay open {a} ms, not told {b} ms, ratio {b / a if a and b else None}; {said[:160]}", flush=True)
    if "divide" in sys.argv:
        c, said = least(new, ribs(n, divide_faces=True))
        print(f"  the same dividing the floor: {c} ms; {said[:300]}", flush=True)

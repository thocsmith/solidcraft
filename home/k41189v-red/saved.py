"""saved.py OLD NEW CASES.json: each Midsurface that OLD builds without `steps`, saved by OLD and opened by NEW: it opens as saved,
an edit of `stitch` gives what OLD gives for it, and an edit to each choice at the steps is undone and redone.
A failure: opened differently, the plain edit differs, Undo or Redo gives something else. An edit to `steps` that is refused is listed."""
import json, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
sys.argv, argv = sys.argv[:1], sys.argv[1:]
from verify import call, differs, M
old, new, cases = argv[0], argv[1], json.load(open(argv[2]))["cases"]
T = 120
def edit(name, **k): return {"command": "timeline.edit", "params": {"feature": name, "set": k}}
U, R = {"command": "edit.undo", "params": {}}, {"command": "edit.redo", "params": {}}
def one(c):
    bad, said, built = [], [], 0
    with tempfile.TemporaryDirectory() as d:
        f = d+"/s.sc"; cmds = [dict(x, params=dict(x["params"])) for x in c["commands"]]; cmds[-1]["params"]["name"] = "Mids"
        a = call(old, cmds+[M], T, save=f)
        if a["s"] != "ok": return c["name"], None, None, 0
        go = [{"command": "doc.open", "params": {"path": f}}, M]
        n = call(new, go, T)
        if n["s"] != "ok": return c["name"], ["not opened: "+n["why"]], said, 0
        x = differs(n["bodies"], a["bodies"])
        if x: bad.append("opened: "+x)
        if any("came out differently" in w for w in n["warn"]): bad.append("opened with the note that it came out differently")
        e = go+[edit("Mids", stitch=False), M]
        p, q = call(old, e, T), call(new, e, T)
        if p["s"] != q["s"]: bad.append(f"plain edit: {p['s']} -> {q['s']}: {(q['why'] or p['why'])[:200]}")
        elif p["s"] == "ok" and differs(q["bodies"], p["bodies"]): bad.append("plain edit: "+differs(q["bodies"], p["bodies"]))
        for how in ("connected", "one_level"):
            r = call(new, go+[edit("Mids", steps=how), M, U, M, R, M], T)
            if r["s"] != "ok": said.append(f"{how}: {r['s']}: {r['why'][:200]}"); bad += [how+" crashes"] if r["s"] in ("crash", "timeout") else []; continue
            m = r["measures"]; built += 1
            if len(m) < 4: bad.append(f"{how}: {len(m)} measurements"); continue
            for what, x in (("Undo", differs(m[-2], m[-4])), ("Redo", differs(m[-1], m[-3]))):
                if x: bad.append(f"{how}, {what}: {x}")
    return c["name"], bad, said, built
with ThreadPoolExecutor(2) as pool: out = list(pool.map(one, cases))
for n, bad, said, _ in out:
    for x in bad or []: print("BAD", n, "|", x)
    for x in said or []: print("   ", n, "|", x)
ran = [x for x in out if x[1] is not None]; n = sum(bool(x[1]) for x in ran)
print(f"{len(cases)} cases, {len(ran)} saved by the old CLI, {sum(x[3] for x in ran)} edits to `steps` built, {n} with a problem")
sys.exit(1 if n or not ran else 0)

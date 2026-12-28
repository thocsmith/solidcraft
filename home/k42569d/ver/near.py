"""near.py OLD.json NEW.json CASES.json: how far each patch leaves the heights of its loop, before and after.
Walls between a loop and its copy, both patched, stitched as W (or the lower patch E alone). Where the
result changed the old one must have run out; a new one that runs out must say so. Heights along z."""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import verify
old, new = (json.load(open(f))["results"] for f in sys.argv[1:3])
cases, _ = verify.expand(verify.load([sys.argv[3]]), list(verify.vary.KINDS))
bad = same = 0; moved = []; built = []


def past(c, r):
    names, z = {}, None
    for x in c["commands"]:
        p = x.get("params") or {}
        if x["command"] == "sketch.create3d": z = names.setdefault(p["name"], [])
        elif x["command"] in ("sketch.line3d", "sketch.spline3d"): z += [q[2] for q in p["points"]]
    lo, hi, up = min(names["P"]), max(names["P"]), min(names["Q"])-min(names["P"]); E = r["bodies"].get("E")
    b = (E or next(iter(r["bodies"].values())))["box"]
    return max(lo-b[2], b[5]-hi-(0 if E else up))/(hi-lo)


for c in cases:
    k = c["name"]; o, n = old[k], new[k]
    if o["s"] != "ok" and n["s"] == "ok" and c.get("kind") != "turn": built.append((k, past(c, n)))
    if o["s"] != "ok" or n["s"] != "ok": continue
    faces = lambda r: {a: b["faces"] for a, b in r["bodies"].items()}
    told = any("past its loop" in w for w in n["warn"])
    if verify.same(n["bodies"], o["bodies"], 1e-5):
        same += 1
        if c.get("kind") != "turn" and past(c, o) > 0.1: print("    as before", k, f"{past(c, o):.3f} past", "with the warning" if told else "without a warning")
    elif c.get("kind") == "turn": print("   ", k, faces(o), "->", faces(n))
    else:
        a, b = past(c, o), past(c, n); moved.append(k)
        wrong = a < 0.05 or b > 0.1 and not told; bad += wrong
        print("BAD" if wrong else "   ", f"{k}: ran {a:.3f} of the loop's height past it, now {b:.3f}; faces {faces(o)} -> {faces(n)}")
for k, b in built: print("    newly built", k, f"{b:.3f} past"); bad += b > 0.1
print(f"{same} the same, {len(moved)} changed, {len(built)} newly built, {bad} bad")
sys.exit(bad > 0)

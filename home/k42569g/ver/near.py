"""near.py OLD.json NEW.json CASES.json: how far each patch leaves the heights of its loop, before and after.
Walls between a loop and its copy, both patched, stitched as W (or the lower patch E alone). Heights are along
the normal of the loop's own mean plane, which is what the patch is judged by: a case whose loop leans is measured
on its twin turned level. A changed result must have run out by more than is told; whatever runs out now must say so,
but for a crown that asks for it. A variant must go the way of its case."""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import verify
from level import least, past
old, new = (json.load(open(f))["results"] for f in sys.argv[1:3])
cases, _ = verify.expand(verify.load([sys.argv[3]]), list(verify.vary.KINDS))
by = {c["name"]: c for c in cases}; way = {}; bad = 0; count = {}
faces = lambda r: ", ".join(f"{a} {b['faces']}" for a, b in r["bodies"].items())


def kind(k):
    o, n = old[k], new[k]
    if n["s"] != "ok": return "refused" if o["s"] != "ok" else "newly refused"
    return "newly built" if o["s"] != "ok" else "same" if verify.same(n["bodies"], o["bodies"], 1e-5) else "changed"


for c in cases:
    k = c["name"]
    if k.endswith(" level"): continue
    w = way[k] = kind(k); count[w] = count.get(w, 0)+1; wrong = w == "newly refused"; said = ""
    if c.get("of"): wrong |= w != way[c["of"]]
    else:
        t = by.get(k+" level", c); tk = t["name"]; o, n = old[tk], new[tk]; height, worth = least(c)
        if kind(tk) != w: wrong = True; said += f"; turned level: {kind(tk)}"
        for r, q in ((old[k], o), (new[k], n)):  # turning changes no area
            if r["s"] == q["s"] == "ok" and any(abs(q["bodies"][b]["area"]-r["bodies"][b]["area"]) > 1e-4*r["bodies"][b]["area"] for b in r["bodies"]): said += "; another area when level"
        a = past(t, o) if o["s"] == "ok" else None; b = past(t, n) if n["s"] == "ok" else None
        told = any("past its loop" in x for x in new[k]["warn"]); crown = any((x.get("params") or {}).get("crown") for x in c["commands"])
        if w == "changed": wrong |= a <= worth
        if b is not None and b > worth: wrong |= not told and not crown
        if b is not None and b <= worth: wrong |= told
        show = lambda x: "refused" if x is None else f"{x:.4g} mm, {x/height:.3f} of the height"
        said = f"past {show(a)} -> {show(b)} (loop {height:.4g} mm high, told over {worth:.4g})"+(", with the warning" if told else ", a crown asks for it" if crown and b and b > worth else "")+said
    bad += wrong; print("BAD" if wrong else "   ", f"{k}: {w}; {faces(old[k])} -> {faces(new[k])}; {said}")
print(", ".join(f"{v} {k}" for k, v in count.items())+f"; {bad} bad")
sys.exit(bad > 0)

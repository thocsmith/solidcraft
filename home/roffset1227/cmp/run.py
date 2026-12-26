"""run.py CLI CASES: each script's result against its value by hand and against the last release's result."""
import json, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
CLI, M = sys.argv[1], {"command": "inspect.measure", "params": {}}
import os
CLI = os.path.abspath(CLI)


def say(v, out):
    if isinstance(v, dict):
        for k, x in v.items():
            if k in ("warning", "warnings", "note", "notes") and x: out += [str(y) for y in (x if isinstance(x, list) else [x])]
            else: say(x, out)
    elif isinstance(v, list):
        for x in v: say(x, out)
    return out


def run(c):
    with tempfile.TemporaryDirectory() as d:
        json.dump({"commands": c["commands"] + ([] if c["commands"][-1] == M else [M])}, open(d + "/c.json", "w"))
        try: p = subprocess.run([CLI, "run", d + "/c.json", "--param-check", "strict", "--results", "--timings"], capture_output=True, text=True, timeout=300, cwd=d)
        except subprocess.TimeoutExpired: return {"s": "timeout", "why": "300 s", "b": {}, "w": [], "t": 300}
    try: j = json.loads(p.stdout)
    except ValueError: j = {}
    res = j.get("results", []) if isinstance(j, dict) else j
    ms = [x for x in res if isinstance(x, dict) and "body_count" in x and "bodies" in x]
    b = {x["name"]: [abs(x.get("area_mm2") or 0), x.get("faces"), (x.get("kernel") or x).get("edges")] for x in ms[-1]["bodies"]} if ms else {}
    ok = p.returncode == 0 and ms
    return {"s": "ok" if ok else "refused", "why": "" if ok else " ".join(p.stderr.split())[-300:], "b": b, "w": say(res, []), "t": (j.get("total_ms", 0) if isinstance(j, dict) else 0) / 1000}


def near(a, b, tol): return abs(a - b) <= tol * max(abs(b), 1e-12)


cases, bad = json.load(open(sys.argv[2])), 0
for c, r in zip(cases, ThreadPoolExecutor(3).map(run, cases)):
    w, old, tol, miss = c.get("want") or {}, c["release"], c.get("tol") or 1e-5, []
    if r["s"] != "ok": miss.append(r["s"] + " " + r["why"])
    else:
        area = sum(x[0] for x in r["b"].values())
        if w.get("area") is not None and not near(area, w["area"], tol): miss.append(f"area {area} by hand {w['area']}")
        for n, a in (w.get("areas") or {}).items():
            if n not in r["b"] or not near(r["b"][n][0], a, tol): miss.append(f"{n} {r['b'].get(n)} by hand {a}")
        if w.get("bodies") is not None and len(r["b"]) != w["bodies"]: miss.append(f"{len(r['b'])} bodies by hand {w['bodies']}")
        want = w.get("warning")
        if want is True and not r["w"]: miss.append("no warning")
        if isinstance(want, str) and not any(want in x for x in r["w"]): miss.append(f"no warning with {want!r}")
    same = old["s"] == r["s"] and set(old["b"]) == set(r["b"]) and all(near(r["b"][n][0], x[0], 1e-6) and r["b"][n][1:] == x[1:] for n, x in old["b"].items())
    kind = "same" if same else "newly built" if old["s"] != "ok" and r["s"] == "ok" else "newly refused" if old["s"] == "ok" != r["s"] else "both refuse" if r["s"] != "ok" else "differs"
    if same and sorted(old["w"]) != sorted(r["w"]): kind = "same, other words"
    bad += bool(miss)
    print("FAILED" if miss else "ok", kind, "|", c["name"], "|", r["b"], f"{r['t']:.2f}s", "| release", old["b"], "|", "; ".join(miss), "|", (r["w"] or [""])[0][:200] if kind != "same" else "")
sys.exit(bad > 0)

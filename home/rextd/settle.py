# settle.py CLI settle.json : extensions with areas worked out apart from the kernel (tor.py, area2.cpp of
# lanes/extend-stack/eng3; the rows "part ..." by the closed form in tube/part.py; body T is their cutter). BAD (exit 1): refused, another warning than the one meant, or an area off.
import json, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
cli, rows = sys.argv[1], json.load(open(sys.argv[2]))
def one(q):
    try: p = subprocess.run([cli, "run", "-", "--results"], input=json.dumps({"commands": q["commands"]}), capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired: return q, "TIMEOUT", None
    if p.returncode: return q, " ".join(p.stderr.split())[-300:], None
    r = [x for x in json.loads(p.stdout) if isinstance(x, dict)]
    a = [b["area_mm2"] for x in r for b in x.get("bodies", []) if isinstance(b, dict) and b.get("name") != "T" and "area_mm2" in b]
    return q, " ".join(x["warning"] for x in r if x.get("warning")), a[-1] if a else None
bad = 0
with ThreadPoolExecutor(4) as ex:
    for q, w, a in ex.map(one, rows):
        why = []
        if a is None: why.append("not built")
        elif abs(a - q["area"]) > q.get("tol", 1e-3): why.append("area off by %.6f" % (a - q["area"]))
        if (q["warn"] not in w) if q["warn"] else bool(w): why.append("warning")
        if w.count("at its middle only") > 1: why.append("two at the middle")
        bad += bool(why)
        print("BAD " + ", ".join(why) if why else "ok", "|", q["name"], a, "for", q["area"], "|", w[:260], flush=True)
print("bad:", bad); sys.exit(bad > 0)

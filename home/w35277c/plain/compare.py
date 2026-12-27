"""compare.py CLI CASES [--write]: runs each case and compares what comes out with what 0.73.0 made of it.

A case is a name and its commands. What is compared: each command's error, each body's name, face and edge count and
volume, and what the saved design holds for the features' picks (the regions' curves, once a chord) and edges."""
import concurrent.futures, json, os, subprocess, sys, tempfile, zipfile

cli, path, write = os.path.abspath(sys.argv[1]), sys.argv[2], "--write" in sys.argv
cases = json.load(open(path))


def picks(feature):
    keep = {k: feature[k] for k in ("profiles", "profile", "sections", "edge_names", "face_names", "curves") if k in feature}
    return json.dumps([feature["type"], keep], sort_keys=True)


def run(case):
    with tempfile.TemporaryDirectory() as d:
        json.dump({"commands": case["commands"] + [{"command": "inspect.measure", "params": {}}]}, open(d + "/c.json", "w"))
        r = subprocess.run([cli, "run", d + "/c.json", "--param-check", "strict", "--results", "--save", d + "/c.sc"], capture_output=True, text=True)
        try:
            out = json.loads(r.stdout)
        except ValueError:
            return {"error": "no reply: " + r.stderr[-300:]}
        if isinstance(out, dict):
            return {"error": out["error"]["error"] if isinstance(out.get("error"), dict) else str(out)[:300]}
        bodies = [[b["name"], b["faces"], b["edges"], b.get("volume_mm3") or 0.0] for b in out[-1]["bodies"]]
        said = [str(x["warning"]) for x in out if isinstance(x, dict) and x.get("warning")]
        doc = json.load(zipfile.ZipFile(d + "/c.sc").open("document.json"))
        return {"bodies": bodies, "said": said, "picks": [picks(f) for f in doc["features"] if f["type"] != "sketch"]}


def same(a, b):
    if "error" in a or "error" in b:
        return a.get("error") == b.get("error")
    close = lambda x, y: x[:3] == y[:3] and abs(x[3] - y[3]) <= 1e-9 * max(abs(x[3]), abs(y[3]), 1e-6)
    return len(a["bodies"]) == len(b["bodies"]) and all(map(close, a["bodies"], b["bodies"])) and a["said"] == b["said"] and a["picks"] == b["picks"]


with concurrent.futures.ThreadPoolExecutor(int(os.environ.get("JOBS", "4"))) as pool:
    got = list(pool.map(run, cases))
if write:
    for case, g in zip(cases, got):
        case["was"] = g
    json.dump(cases, open(path, "w"))
    errors = sum("error" in g for g in got)
    print(len(cases), "cases,", errors, "refused")
    sys.exit()
wrong = 0
for case, g in zip(cases, got):
    if not same(case["was"], g):
        wrong += 1
        cut = lambda x: json.dumps({k: v for k, v in x.items() if k != "picks"})[:700]
        print("DIFFERS", case["name"], "\n   was", cut(case["was"]), "\n   now", cut(g))
        if case["was"].get("picks") != g.get("picks"):
            for a, b in zip(case["was"].get("picks", []), g.get("picks", [])):
                if a != b:
                    print("   pick was", len(a), a[:200], "\n   pick now", len(b), b[:200])
print(f"{len(cases)} cases, {wrong} differ from 0.73.0")
sys.exit(bool(wrong))

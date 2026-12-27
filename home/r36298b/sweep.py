#!/usr/bin/env python3
"""Runs a feature over generated sheets with a CLI, against areas worked out without the kernel, and reports by class. Standard library only.

  sweep.py extend CLI [--old CLI] [--n 600] [--sign +|-|both] [--seed 1] [--jobs 3] [--minutes 20] [--only KIND,..] [--out DIR]
  sweep.py offset_curve CLI ...
  sweep.py report DIR
  sweep.py recheck DIR OLD          the failures of a run again with OLD (a branch's CLI runs on the server or CI, the releases are here)
  sweep.py save FEATURE OLD --n 60 --out DIR    designs saved by OLD, small enough to travel;  sweep.py open DIR CLI   opened there, D changed, areas by hand
CLI: a path, a release (0.74.0) or `release` (the latest in ~/solidcraft-releases).
--old also runs what the new one refuses or gets wrong, and saves every 6th right case with OLD, opens it with both, changes the distance there.
Writes DIR/cases.jsonl (every case, its outcome) and DIR/examples/*.json (the smallest script of each class of failure, to run by hand).
A feature is a function in features.py: (sheet, choice) -> its commands, the expected area and what the case is (axes of the report).
"""
import argparse, collections, concurrent.futures, json, math, os, random, re, subprocess, sys, tempfile, time
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__)); V = os.environ.get("SOLIDCRAFT_VERIFY", os.path.expanduser("~/.claude/skills/solidcraft-verify/scripts"))
sys.path[:0] = [HERE, V]
import verify, vary, sheets, features
from sheets import Frame, cmd

M = cmd("inspect.measure")
BAD = ("wrong, no message", "wrong, with a message", "refused, there is room", "named distance refused", "hangs or crashes", "saved: changes, no message", "saved: does not follow", "next step fails", "strip: other shape", "gap: wrong", "gap: not said", "gap: said, none is due", "built, should be refused", "message missing", "message where none is due", "does not follow")


def area_s(m):
    """The area of the body S where the measure lists it, else of everything."""
    return next((abs(b["area_mm2"]) for b in m.get("bodies") or [] if b.get("name") == "S" and b.get("area_mm2") is not None), m["total"]["area_mm2"])


def call(cli, cmds, timeout, into=None, save=None):
    """verify.call, with the replies kept."""
    with tempfile.TemporaryDirectory() as d:
        json.dump({"commands": cmds}, open(d+"/c.json", "w")); t = time.time()
        a = ["nice", "-n", "15", cli, "run", d+"/c.json", "--param-check", "strict", "--results"]+(["--in", into] if into else [])+(["--save", save] if save else [])
        try: r = subprocess.run(a, capture_output=True, text=True, errors="replace", cwd=d, timeout=timeout)
        except subprocess.TimeoutExpired: return dict(s="timeout", why=f"over {timeout:g} s", t=timeout, res=[], areas=[], warn=[])
    try: j = json.loads(r.stdout)
    except ValueError: j = {}
    res = j.get("results", []) if isinstance(j, dict) else j
    out = dict(s="ok", why="", t=time.time()-t, res=res, areas=[area_s(x) for x in res if isinstance(x, dict) and "body_count" in x], warn=verify.warnings(res, []))
    if r.returncode < 0 or "panicked at" in r.stderr: out.update(s="crash", why=r.stderr.strip()[-300:])
    elif r.returncode: out.update(s="refused", why=(re.findall(r"^error: (.*)", r.stderr, re.M) or [r.stderr.strip()[-300:]])[-1])
    return out


def choose(feature, i, seed, kinds, signs):
    """Case i: the kind goes round, everything else is drawn, so that every pair of values comes up."""
    rng = random.Random(f"{seed}/{i}"); kind = kinds[i % len(kinds)]; size = rng.choice([.5, 5, 20, 80, 400, 3000]); place = rng.choice(["origin", "turned", "far"])
    turn = vary.rotation(rng.uniform(10, 350), [rng.gauss(0, 1) for _ in range(3)]) if place != "origin" else None
    F = Frame(turn, [rng.uniform(-1, 1)*4000 for _ in range(3)] if place == "far" else (0, 0, 0))
    s = sheets.KINDS[kind](size, lambda a, b: rng.uniform(a, b), F)
    s.F = F; c = features.FEATURES[feature](s, rng, size, signs); c["axes"] = {"kind": kind, "face": s.face, "size": size, "place": place, **c["axes"]}
    c["area0"], c["i"] = None if "base" in c else s.area, i; c.setdefault("base", s.commands); c["size"] = size
    return c


def longest(why):
    m = re.search(r"([\d.]+(?:e-?\d+)?)\s*(?:mm)?\s*(?:is the longest|works|builds|is as far)", why) or re.search(r"(?:longest|largest|farthest|at most|up to)[^\d]{0,60}([\d.]+(?:e-?\d+)?)", why)
    return float(m.group(1).rstrip(".")) if m else None


def near_to(a, b, tol):
    """Numbers, or a curve's two ends in either order."""
    if isinstance(b, list) and isinstance(a, list): return min(max(math.dist(p, q) for p, q in zip(x, b)) for x in (a, a[::-1])) <= tol
    return a == b if isinstance(a, (str, list)) or isinstance(b, (str, list)) else abs(a-b) <= tol


def judge(c, cli, old, timeout):
    pre = [cmd("parameters.add", name="D", expression=f"{c['value']:.12g} mm")]+c["base"]; D = c["value"]; out = {}
    r = call(cli, pre+[M]+c["commands"]+[M], timeout); want, tol = c["want"], c["tol"]; near = lambda a, b: near_to(a, b, tol)
    A = r["areas"]; got = A[-1] if A else None
    if c.get("read") and r["s"] == "ok": got = c["read"](r)
    out.update(t=round(r["t"], 2), why=r["why"][:300], got=got, warn=[w[:200] for w in r["warn"][:2]])
    if want is None and c.get("ref"):
        q = call(cli, pre+[M]+c["ref"]+[M], timeout); G = c["read"] if c.get("read") else lambda q: q["areas"][-1]; out["ref"] = q["why"][:200] if q["s"] != "ok" else G(q)
        want = "refused" if q["s"] == "refused" else G(q) if q["s"] == "ok" else None; out["want"] = want
    if want == "refused" and r["s"] in ("ok", "refused") and A: out["o"] = "right" if r["s"] == "refused" else "built, should be refused"; return out
    if not A and r["s"] == "refused" or A and c["area0"] and abs(A[0]-c["area0"]) > 1e-6*c["area0"]: out["o"] = "the sheet itself is not as drawn"; return out
    if r["s"] in ("timeout", "crash"): out["o"] = "hangs or crashes"
    elif r["s"] == "refused":
        out["o"] = "refused, no room or not known" if want is None else "refused as not supported yet" if "not supported" in r["why"] else "refused, there is room"
        n = longest(r["why"])
        if n and c.get("again"):
            q = call(cli, pre+[M]+c["again"](math.copysign(n*(1-1e-6), D))+[M], timeout); out["named"] = n
            if q["s"] != "ok": out["o"] = "named distance refused"; out["why"] += " || "+q["why"][:200]
    elif want is None: out["o"] = "built, no value by hand"
    elif near(got, want): out["o"] = "right"
    else: out["o"] = "wrong, with a message" if r["warn"] else "wrong, no message"
    if out["o"] == "right" and "say" in c:
        m = [w for w in r["warn"] if " mm" in w]; ok = bool(m) == bool(c["say"])
        if not ok: out["o"] = "message missing" if c["say"] else "message where none is due"
    if out["o"] == "right" and c.get("follow"):
        e, w2 = c["follow"]; X = c.get("after", []); G = c.get("read") or (lambda q: q["areas"][-1])
        with tempfile.TemporaryDirectory() as d:
            ch = lambda e: cmd("parameters.change", name="D", expression=f"{e:.12g} mm"); q = call(cli, pre+c["commands"]+[ch(e)]+X+[M], timeout, save=d+"/s.sc"); out["followed"] = True
            if q["s"] != "ok" or not near(G(q), w2): out["o"] = "does not follow"; out["why"] = q["why"][:300] or f"{G(q)}, by hand {w2}"
            else:
                q1 = call(cli, [cmd("doc.open", path=d+"/s.sc")]+X+[M], timeout); q = call(cli, [cmd("doc.open", path=d+"/s.sc"), ch(D)]+X+[M], timeout)
                if q["s"] != "ok" or q1["s"] != "ok" or not near(G(q1), w2) or not near(G(q), want): out["o"] = "does not follow"; out["why"] = "reopened: "+(q["why"][:300] or f"{G(q1)}, {G(q)}, by hand {w2}, {want}")
    if c.get("read_gap") and r["s"] == "ok":
        g, = c["read_gap"](r); out["got"], out["want"] = g, c["gap"]; out["note"] = c.get("note"); out["areas"] = A; t = max(2e-3*c["gap"], 1.1e-3 if c["gap"] > .01 else .1*c["gap"], 1e-5)
        out["o"] = "right" if abs(g-c["gap"]) <= t else "gap: not said" if g == 0 else "gap: said, none is due" if c["gap"] == 0 else "gap: wrong"
        if c["more"] and abs(A[-1]-A[0]-c["more"]) > 1e-4*c["more"]+1e-6*A[0]: out["o"] = "strip: other shape"; out["why"] = f"{A[-1]-A[0]} added, by hand {c['more']}"
    if old and out["o"] in ("refused, there is room", "refused as not supported yet", "refused, no room or not known", "wrong, no message", "wrong, with a message", "hangs or crashes"):
        o = call(old, pre+[M]+c["commands"]+[M], timeout); B = o["areas"]
        out["old"] = o["s"] if o["s"] != "ok" else "right" if want is not None and near(c["read"](o) if c.get("read") else B[-1], want) else "the same" if A and len(A) > 1 and near(A[-1], B[-1]) else "builds"
    if out["o"] == "right" and c["i"] % 5 == 0 and c.get("next"):
        n = call(cli, pre+c["commands"]+c["next"][0], timeout); v = next((x["total"].get("volume_mm3") for x in reversed(n["res"]) if isinstance(x, dict) and "total" in x), None)
        if n["s"] != "ok" or abs((v or 0)-c["next"][1]) > 1e-5*c["next"][1]: out["o"] = "next step fails"; out["why"] = n["why"][:300] or f"volume {v}, by hand {c['next'][1]}"
    if old and out["o"] == "right" and c["i"] % 6 == 1 and c.get("other"):
        with tempfile.TemporaryDirectory() as d:
            f = d+"/saved.sc"; a = call(old, pre+c["commands"]+[M], timeout, save=f)
            if a["s"] == "ok":
                ch = cmd("parameters.change", name="D", expression=f"{c['other'][0]:.12g} mm"); b, e = (call(x, [cmd("doc.open", path=f), M, ch, M], timeout) for x in (cli, old)); out["saved"] = True
                if b["s"] != "ok" or not near(b["areas"][0], a["areas"][-1]) and not b["warn"]: out["o"] = "saved: changes, no message"; out["why"] = b["why"][:300] or f"{a['areas'][-1]} -> {b['areas'][0]}"
                elif not near(b["areas"][-1], c["other"][1]): out["o"] = "saved: does not follow"; out["why"] = f"{b['areas'][-1]}, by hand {c['other'][1]}, the old one {e['areas'][-1:]}"
    return out


def recheck(d, old):
    R = [json.loads(l) for l in open(d+"/cases.jsonl")]
    for r in R:
        if r["o"] in BAD or r["o"].startswith("refused"):
            o = call(old, r["script"], 60); v = o["areas"][-1] if o["areas"] else None
            r["old"] = o["s"] if o["s"] != "ok" else "builds" if isinstance(r["want"], (str, list)) else "right" if r["want"] and abs(v-r["want"]) < 1e-5*r["want"] else "the same" if r["got"] and abs(v-r["got"]) < 1e-6*v else "builds"
    open(d+"/cases.jsonl", "w").writelines(json.dumps(r)+"\n" for r in R); return report(d)


def save(feature, old, d, n, seed, signs):
    d = os.path.abspath(d); os.makedirs(d, exist_ok=True); kinds, out = list(sheets.KINDS), []
    for i in range(20*n):
        if len(out) >= n: break
        c = choose(feature, i, seed, kinds, signs)
        if c.get("skip") or not c.get("other"): continue
        f = f"{i}.sc"; r = call(old, [cmd("parameters.add", name="D", expression=f"{c['value']:.12g} mm")]+c["base"]+c["commands"]+[M], 60, save=f"{d}/{f}")
        if r["s"] == "ok": out.append(dict(file=f, axes=c["axes"], area=r["areas"][-1], D=c["other"][0], want=c["other"][1], tol=c["tol"]))
    json.dump(out, open(d+"/saved.json", "w"), indent=1); print(len(out), "designs saved in", d); return 0


def opened(d, cli):
    bad = 0; L = json.load(open(d+"/saved.json"))
    for x in L:
        r = call(cli, [cmd("doc.open", path=os.path.abspath(f"{d}/{x['file']}")), M, cmd("parameters.change", name="D", expression=f"{x['D']:.12g} mm"), M], 60); A = r["areas"]; w = []
        if r["s"] != "ok": w.append(r["why"][:200])
        elif abs(A[0]-x["area"]) > x["tol"] and not r["warn"]: w.append(f"opens as {A[0]}, saved {x['area']}, no message")
        if len(A) > 1 and abs(A[1]-x["want"]) > x["tol"]: w.append(f"changed: {A[1]}, by hand {x['want']}")
        if w: bad += 1; print("BAD", x["file"], x["axes"], "; ".join(w))
    print(f"{len(L)} opened and changed, {bad} bad"); return bad > 0


def report(d, show=False):
    R = [json.loads(l) for l in open(d+"/cases.jsonl")]; n = collections.Counter(r["o"] for r in R); os.makedirs(d+"/examples", exist_ok=True)
    print(f"{len(R)} cases, {sum(r['t'] for r in R)/len(R):.2f} s each, the slowest {max(r['t'] for r in R):.1f} s, {sum('saved' in r for r in R)} also saved by the old one, opened and changed")
    for k, v in n.most_common(): print(f"  {v:5d}  {k}")
    S = [r for r in R if r["o"] in BAD or r["o"] == "right"]; bad = [r for r in S if r["o"] in BAD]; mean = len(bad)/max(1, len(S))
    if not bad: print("nothing wrong among those with a value by hand"); return 0
    print("\nBy class (bad of judged), where it is well above the average of %.0f%%:" % (100*mean))
    for ax in S[0]["axes"]:
        g = collections.defaultdict(list)
        for r in S: g[str(r["axes"].get(ax))].append(r["o"] in BAD)
        for k, v in sorted(g.items(), key=lambda x: -sum(x[1])/len(x[1])):
            if sum(v) >= 2 and sum(v)/len(v) > max(1.5*mean, .05): print(f"  {ax} = {k}: {sum(v)} of {len(v)}")
    print("\nFailures, by outcome, sheet and edge (how many of the judged cases of that sheet and edge), the plainest one kept in examples/:")
    key = lambda r: (r["axes"]["kind"], r["axes"].get("edge"), r["axes"].get("picks", "one")); g = collections.defaultdict(list); tot = collections.Counter(map(key, S))
    for r in bad: g[(r["o"], *key(r))].append(r)
    plain = lambda r: (r["axes"]["place"] != "origin", abs(math.log(r["axes"]["size"]/20)), len(json.dumps(r["script"])))
    for i, (k, v) in enumerate(sorted(g.items(), key=lambda x: (BAD.index(x[0][0]), -len(x[1])))):
        r = min(v, key=plain); f = f"{d}/examples/{i:02d}-{re.sub('[^a-z]+', '-', k[0].lower())}-{k[1]}-{k[2]}-{k[3]}.json".replace(" ", "_"); json.dump({"commands": r["script"]}, open(f, "w"), indent=1)
        old = collections.Counter(x["old"] for x in v if "old" in x)
        print(f"  {k[0]}: {k[1]}, {k[2]}, {k[3]}: {len(v)} of {tot[k[1:]]}{'; the old one: '+str(dict(old)) if old else ''}\n      {f}\n      got {r['got']}, by hand {r['want']}; {r['why'] or r['warn'] or 'no message'}")
        if show: print("      "+json.dumps(dict(commands=r["script"]), separators=(",", ":")))
    slow = sorted(R, key=lambda r: -r["t"])[:3]
    if slow[0]["t"] > 5: print("\nSlowest:", *[f"{r['t']} s {r['axes']}" for r in slow], sep="\n  ")
    return 1


def main():
    if sys.argv[1:2] == ["report"]: return report(sys.argv[2].rstrip("/"))
    if sys.argv[1:2] == ["recheck"]: return recheck(sys.argv[2].rstrip("/"), verify.find_cli(sys.argv[3]))
    if sys.argv[1:2] == ["open"]: return opened(sys.argv[2], verify.find_cli(sys.argv[3]))
    saving = sys.argv[1:2] == ["save"]
    if saving: del sys.argv[1]
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter); p.add_argument("feature", choices=list(features.FEATURES)); p.add_argument("cli")
    p.add_argument("--old"); p.add_argument("--show", action="store_true", help="print the examples too (a CI log is all that comes back)"); p.add_argument("--along", action="store_true", help="neighbours run on along their own curves (#37142), not straight"); p.add_argument("--n", type=int, default=600); p.add_argument("--sign", default="+"); p.add_argument("--seed", default="1"); p.add_argument("--jobs", type=int, default=3)
    p.add_argument("--minutes", type=float, default=20); p.add_argument("--timeout", type=float, default=60); p.add_argument("--only"); p.add_argument("--out")
    a = p.parse_args(); import outline; outline.ALONG = a.along; cli, old = verify.find_cli(a.cli), a.old and verify.find_cli(a.old); d = (a.out or f"{HERE}/runs/{a.feature}-{time.strftime('%m%d-%H%M%S')}").rstrip("/"); os.makedirs(d, exist_ok=True)
    if saving: return save(a.feature, cli, d, a.n, a.seed, a.sign)
    kinds = [k for k in a.only.split(",")] if a.only else [k for k in sheets.KINDS]; end = time.time()+60*a.minutes; f = open(d+"/cases.jsonl", "w")
    def one(i):
        if time.time() > end: return None
        c = choose(a.feature, i, a.seed, kinds, a.sign)
        if c.get("skip"): return None
        r = judge(c, cli, old, a.timeout)
        r.update(i=i, axes=c["axes"], want=r.get("want", c["want"]), no=c.get("no"), script=[cmd("parameters.add", name="D", expression=f"{c['value']:.12g} mm")]+c["base"]+c["commands"]+[M]); return r
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as e:
        for r in e.map(one, range(a.n)):
            if r: f.write(json.dumps(r)+"\n"); f.flush()
    f.close(); print(cli, "\n"+d); return report(d, a.show)


if __name__ == "__main__": sys.exit(main())

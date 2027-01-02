#!/usr/bin/env python3
"""Runs SolidCraft command scripts with a CLI, checks hand values and variants, and compares two CLIs. Python standard library only.

  verify.py run CLI CASES...            measure, check hand values, check variants against their case
  verify.py compare OLD NEW CASES...    the same with NEW, and sort every case by how NEW differs from OLD
  verify.py expand CASES... --out F     write the cases with their variants to a file, run nothing
CLI, OLD, NEW: a path, a release (0.70.0) or `release` (the latest). OLD may also be a file written by --json.
CASES: case files, plain {"commands": [...]} scripts, or folders of them. The format is in SKILL.md.
Exit: 0 fine; 1 newly refused, a new hang or crash, a hand value missed, or (run) a variant that disagrees with its case; 2 wrong usage.
"""
import argparse, collections, concurrent.futures, glob, hashlib, json, os, re, subprocess, sys, tempfile, time
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vary

M = {"command": "inspect.measure", "params": {}}
RELEASES = os.path.expanduser("~/solidcraft-releases")
TOL = 1e-5            # relative, on areas and volumes
SLOWER, AT_LEAST = 3.0, 0.5   # times, and seconds: less than that is the machine's noise


def die(text): print("verify:", text, file=sys.stderr); sys.exit(2)


def find_cli(name):
    if os.path.isfile(name) and os.access(name, os.X_OK): return os.path.abspath(name)
    vs = [v for v in os.listdir(RELEASES) if re.fullmatch(r"\d+(\.\d+)+", v)] if os.path.isdir(RELEASES) else []
    v = max(vs, key=lambda x: [int(n) for n in x.split(".")]) if name == "release" and vs else name
    for d, _, fs in os.walk(os.path.join(RELEASES, v)) if re.match(r"\d", v) else ():
        if "solidcraft-cli" in fs: return os.path.join(d, "solidcraft-cli")
    die(f"no CLI at {name!r}, and no such release in {RELEASES}")


# ---- cases ----

def load(paths, pattern=None):
    out, files = [], []
    for p in paths:
        if not os.path.exists(p): die(f"no such file: {p}")
        files += sorted(glob.glob(os.path.join(glob.escape(p), "**", "*.json"), recursive=True)) if os.path.isdir(p) else [p]
    root = os.path.commonpath([os.path.dirname(os.path.abspath(f)) for f in files]) if files else ""
    for f in files:
        try: d = json.load(open(f))
        except ValueError as e: die(f"{f}: {e}")
        stem = os.path.relpath(os.path.abspath(f), root)[:-5]
        if isinstance(d, dict) and "commands" in d and "cases" not in d: cs = [dict(d, name=d.get("name", stem))]
        elif isinstance(d, dict) and isinstance(d.get("cases"), list): cs = d["cases"]
        elif os.path.isdir(paths[0]) and len(files) > 1: continue        # some other JSON file in the folder
        else: die(f"{f}: neither a script nor a case file")
        for i, c in enumerate(cs):
            if not isinstance(c.get("commands"), list): die(f"{f}: case {i} has no commands")
            c = dict(c, name=str(c.get("name", f"{stem}#{i}")), commands=[x for x in c["commands"] if isinstance(x, dict) and "command" in x])
            if c.get("in"): c["in"] = os.path.join(os.path.dirname(os.path.abspath(f)), c["in"])
            out.append(c)
    n = collections.Counter()
    for c in out:
        n[c["name"]] += 1
        if n[c["name"]] > 1: c["name"] += f"#{n[c['name']]}"
    if pattern: out = [c for c in out if re.search(pattern, c["name"])]
    if not out: die("no cases")
    return out


def expand(cases, kinds):
    out, skipped = [], []
    for c in cases:
        out.append(c)
        for v, why in vary.variants(c, [k for k in kinds if k in c.get("vary", kinds)]): (skipped if why else out).append((v, why) if why else v)
    return out, skipped


# ---- one run ----

def warnings(v, out):
    if isinstance(v, dict):
        for k, x in v.items():
            if k in ("warning", "warnings", "note", "notes") and x: out += [str(y) for y in (x if isinstance(x, list) else [x])]
            else: warnings(x, out)
    elif isinstance(v, list):
        for x in v: warnings(x, out)
    return out


def bodies(m):
    return {b["name"]: dict(area=abs(b.get("area_mm2") or 0), volume=b.get("volume_mm3"), faces=b.get("faces"),
                            edges=(b.get("kernel") or b).get("edges"), box=[*b["bbox"]["min"], *b["bbox"]["max"]] if b.get("bbox") else None)
            for b in m.get("bodies", [])}


def call(cli, cmds, timeout, into=None, save=None):
    with tempfile.TemporaryDirectory() as d:
        with open(d+"/case.json", "w") as f: json.dump({"commands": cmds}, f)
        a = ["nice", "-n", "15", cli, "run", d+"/case.json", "--param-check", "strict", "--results", "--timings"]
        a += (["--in", into] if into else [])+(["--save", save] if save else []); t0 = time.time()
        try: r = subprocess.run(a, capture_output=True, text=True, errors="replace", cwd=d, timeout=timeout)
        except subprocess.TimeoutExpired: return dict(s="timeout", why=f"stopped after {timeout:g} s", t=timeout, warn=[], bodies={}, measures=[])
    wall = time.time()-t0
    try: j = json.loads(r.stdout)
    except ValueError: j = {}
    res = j.get("results", []) if isinstance(j, dict) else j
    failed = sum(x.get("errors") or 0 for x in res if isinstance(x, dict) and "path" in x and isinstance(x.get("errors"), int))   # doc.open
    ms = [bodies(x) for x in res if isinstance(x, dict) and "body_count" in x and "bodies" in x]
    out = dict(s="ok", why="", t=j.get("total_ms", wall*1000)/1000 if isinstance(j, dict) else wall, warn=warnings(res, []), measures=ms, bodies=ms[-1] if ms else {})
    err = re.findall(r"^error: (.*)", r.stderr, re.M)
    said = [l for l in r.stderr.splitlines() if l.strip() and not l.startswith("error: ")]
    if r.returncode < 0 or "panicked at" in r.stderr: out.update(s="crash", why=(said or [f"signal {-r.returncode}"])[0])
    elif r.returncode: out.update(s="refused", why=(err or [r.stderr.strip()[-300:] or f"exit {r.returncode}"])[-1])
    elif failed: out.update(s="refused", why=f"{failed} features fail: {'; '.join(out['warn'])[:260]}")
    elif not ms: out.update(s="refused", why="no measurement in the reply")
    else: out["warn"] += said[:5]
    return out


def run_case(cli, c, timeout, opener=None):
    if c.get("kind") != "saved":
        cmds = c["commands"]
        if not cmds or cmds[-1]["command"] != M["command"] or cmds[-1].get("params"): cmds = cmds+[M]
        return call(cli, cmds, timeout, c.get("in"))
    # saved by one CLI, opened by another. doc.open (not --in) compares the rebuild with the saved model, says what came out
    # differently and keeps the saved body; Undo then shows the rebuilt one.
    with tempfile.TemporaryDirectory() as d:
        f = d+"/saved.sc"; a = call(cli, c["commands"]+[M], timeout, save=f)
        if a["s"] != "ok": return dict(a, unsaved=True)
        go = [{"command": "doc.open", "params": {"path": f}}, M]; b = call(opener or cli, go, timeout)
        b["note"] = next((w for w in b["warn"] if "came out differently" in w), None)
        if b["note"]:
            u = call(opener or cli, go+[{"command": "edit.undo", "params": {}}, M], timeout)
            if u["s"] == "ok": b["bodies"] = u["bodies"]
        b["saved"] = a["bodies"]
        return b


# ---- judging ----

def near(a, b, tol, unit=0.0): return abs((a or 0)-(b or 0)) <= tol*max(abs(a or 0), abs(b or 0), unit)


def same(a, b, tol=TOL, k=1.0, names=True, box=True):
    """Whether two sets of bodies are the same, `a` being k times the size of `b`. Returns '' only inside `differs`."""
    return not differs(a, b, tol, k, names, box)


def differs(a, b, tol=TOL, k=1.0, names=True, box=True):
    if len(a) != len(b): return f"{len(b)} -> {len(a)} bodies"
    if names and set(a) != set(b): return f"bodies {sorted(b)} -> {sorted(a)}"
    key = lambda x: (x["faces"] or 0, x["edges"] or 0, x["area"])
    pairs = [(n, a[n], b[n]) for n in a] if set(a) == set(b) and names else [("", x, y) for x, y in zip(sorted(a.values(), key=key), sorted(b.values(), key=key))]
    out = []
    for n, x, y in pairs:
        w = []
        if not near(x["area"], y["area"]*k*k, tol): w.append(f"area {y['area']*k*k:.6g} -> {x['area']:.6g}")
        if not near(x["volume"], (y["volume"] or 0)*k**3, tol): w.append(f"volume {(y['volume'] or 0)*k**3:.6g} -> {x['volume'] or 0:.6g}")
        for q in ("faces", "edges"):
            if x[q] != y[q]: w.append(f"{q} {y[q]} -> {x[q]}")
        if box and not w and x["box"] and y["box"]:
            size = max(abs(p-q) for p, q in zip(y["box"][:3], y["box"][3:])) or 1
            if any(abs(p-q) > 1e-3*size for p, q in zip(x["box"], y["box"])): w.append("same size, another place")
        if w: out.append((n+": " if n else "")+", ".join(w))
    return "; ".join(out)


def by_hand(c, r):
    """What misses the hand values, as text."""
    w, tol, B, out = c.get("want") or {}, c.get("tol", TOL), list(r["bodies"].values()), []
    ref = w.get("refused")
    if ref:
        if r["s"] != "refused": return f"must be refused, {'builds' if r['s'] == 'ok' else r['s']}"
        return "" if ref is True or str(ref) in r["why"] else f"refused with other words: {r['why'][:200]}"
    if not [k for k in w if k != "how"]: return ""
    if r["s"] != "ok": return f"{r['s']}: {r['why'][:200]}"
    for k in ("area", "volume"):
        if w.get(k) is not None and not near(sum(b[k] or 0 for b in B), w[k], tol): out.append(f"{k} {sum(b[k] or 0 for b in B):.8g}, by hand {w[k]:.8g}")
        l = w.get("volumes" if k == "volume" else "areas")
        if isinstance(l, dict): out += [f"{k} of {n} {(r['bodies'].get(n) or {}).get(k) or 0:.8g}, by hand {v:.8g}" for n, v in l.items() if not near((r["bodies"].get(n) or {}).get(k), v, tol)]
        elif l is not None:
            got = sorted(b[k] or 0 for b in B)
            if w.get("among"):                          # each value on a body of its own, others allowed
                left = list(got); at = lambda v: next((i for i, x in enumerate(left) if near(x, v, tol)), None); miss = False
                for v in l: miss = miss or (i := at(v)) is None or left.pop(i) is None
            else: miss = len(got) != len(l) or not all(near(p, q, tol) for p, q in zip(got, sorted(l)))
            if miss: out.append(f"{k}s {[round(x, 6) for x in got]}, by hand {sorted(l)}")
    for k, v in (("faces", sum(b["faces"] or 0 for b in B)), ("edges", sum(b["edges"] or 0 for b in B)), ("bodies", len(B))):
        if w.get(k) is not None and v != w[k]: out.append(f"{k} {v}, by hand {w[k]}")
    for axis, v in (w.get("reach") or {}).items():          # how far the bodies reach along x, y or z: [value, within]
        at = max((b["box"]["xyz".index(axis)+3] for b in B if b.get("box")), default=None)
        if at is None or abs(at-v[0]) > v[1]: out.append(f"reaches {axis} = {at}, by hand {v[0]}")
    if w.get("warning") is False and r["warn"]: out.append(f"must not warn: {r['warn'][0][:160]}")
    elif w.get("warning") and not any(w["warning"] is True or str(w["warning"]) in x for x in r["warn"]): out.append("the expected warning is missing")
    return "; ".join(out)


def against_case(c, r, base):
    """How a variant disagrees with the case it was made from, run by the same CLI."""
    if c.get("kind") == "undo" and r["s"] == "ok" and len(r["measures"]) >= 4:
        a, b, u, z = r["measures"][-4:]; d = differs(u, a); e = differs(z, b)
        if d or e: return f"Undo leaves something else: {d}" if d else f"Redo gives something else: {e}"
    if c.get("kind") == "saved": return ""      # compared with what was saved, in `saved_note`
    if (r["s"] == "ok") != (base["s"] == "ok"): return f"{r['s']}, the case itself {'builds' if base['s'] == 'ok' else base['s']}: {(r['why'] or base['why'])[:200]}"
    if r["s"] != "ok": return ""
    return differs(r["bodies"], base["bodies"], c.get("tol", TOL), c.get("scale", 1.0), c.get("kind") != "order", False)


def saved_note(r):
    if r.get("unsaved") or r["s"] != "ok": return ""
    d = differs(r["bodies"], r["saved"])
    if r["note"]: return f"rebuilds as something else, and says so: {d or r['note'][:200]}"
    return f"rebuilds as something else and says nothing: {d}" if d else ""


digits = lambda x: re.sub(r"-?\d[\d.eE+-]*", "#", x)


def sort_case(c, o, n):
    """The class of a case, and what to say about it."""
    if c.get("kind") == "saved":
        if o.get("unsaved"): return "both refuse", "the old one can't save it"
        if n["s"] != "ok": return "newly refused", "opening what the old one saved: "+n["why"]
        d = saved_note(n)
        return ("same", "") if not d else ("different result" if n["note"] else "silent difference", d)
    if n["s"] in ("timeout", "crash") and o["s"] != n["s"]: return "newly refused" if o["s"] == "ok" else "hangs or crashes", f"{n['s']}: {n['why'][:200]} (old: {o['s']}, {o['t']:.2f} s)"
    if n["s"] != "ok" and o["s"] != "ok": return "both refuse", "" if digits(o["why"]) == digits(n["why"]) else f"other words: {o['why'][:150]} -> {n['why'][:150]}"
    if n["s"] != "ok": return "newly refused", f"{n['s']}: {n['why'][:300]}"
    if o["s"] != "ok": return "newly built", f"{brief(n)} (old: {o['why'][:90]})"
    d = differs(n["bodies"], o["bodies"], c.get("tol", TOL)); new = [w for w in n["warn"] if digits(w) not in map(digits, o["warn"])]
    if d: return ("different result", d+" | warns: "+new[0][:200]) if new else ("silent difference", d)
    gone = [w for w in o["warn"] if digits(w) not in map(digits, n["warn"])]
    return "same", "; ".join(["now warns: "+w[:200] for w in new[:1]]+["no longer warns: "+w[:200] for w in gone[:1]])


def slow(o, n): return o["s"] == n["s"] == "ok" and n["t"] > SLOWER*o["t"] and n["t"]-o["t"] > AT_LEAST


def brief(r):
    if r["s"] != "ok": return f"{r['s']}: {r['why'][:260]}"
    b = ", ".join(f"{n} {x['area']:.6f} f{x['faces']} e{x['edges']}"+(f" v{x['volume']:.6f}" if x["volume"] else "") for n, x in r["bodies"].items())
    return (b or "no bodies")+f"  {r['t']:.2f} s"+(f" | warns: {r['warn'][0][:200]}"+(f" (+{len(r['warn'])-1})" if len(r["warn"]) > 1 else "") if r["warn"] else "")


# ---- the commands ----

def sha(c): return hashlib.sha256(json.dumps([c["commands"], c.get("kind"), c.get("in")], sort_keys=True).encode()).hexdigest()[:16]


def all_runs(jobs, n):
    """jobs: {key: function}. The slow end first would need the times; interleaving old and new keeps the comparison fair."""
    with concurrent.futures.ThreadPoolExecutor(n) as e:
        fs = {k: e.submit(f) for k, f in jobs.items()}
        try: return {k: f.result() for k, f in fs.items()}
        except KeyboardInterrupt: [f.cancel() for f in fs.values()]; raise


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("what", choices=("run", "compare", "expand")); p.add_argument("args", nargs="+")
    p.add_argument("--vary", default="", help="all, or some of: "+",".join(vary.KINDS))
    p.add_argument("--only", help="names matching this regular expression")
    p.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2)//2)); p.add_argument("--timeout", type=float, default=60)
    p.add_argument("--json", help="write every result here"); p.add_argument("--out", help="expand: the file to write")
    p.add_argument("--all", action="store_true", help="a line for every case, also the ones that are fine")
    a = p.parse_args(); t0 = time.time(); need = {"run": 1, "compare": 2, "expand": 0}[a.what]
    if len(a.args) <= need: die(f"{a.what} needs {need} CLI(s) and at least one case file")
    kinds = list(vary.KINDS) if a.vary == "all" else [k for k in a.vary.split(",") if k]
    if set(kinds)-set(vary.KINDS): die(f"unknown variation {sorted(set(kinds)-set(vary.KINDS))}; known: {', '.join(vary.KINDS)}")
    cases, skipped = expand(load(a.args[need:], a.only), kinds)
    if a.what == "expand":
        if not a.out: die("expand needs --out")
        json.dump({"cases": [c for c in cases if c.get("kind") != "saved"]}, open(a.out, "w"), indent=1)
        print(f"{len(cases)} cases written"); [print(f"not made: {n}: {w}") for n, w in skipped]; return 0
    new = find_cli(a.args[need-1]); known, old = {}, None
    if a.what == "compare":
        if a.args[0].endswith(".json"):
            f = json.load(open(a.args[0])); old, known = f["cli"], {k: v for k, v in f["results"].items()}
            if not os.path.isfile(old): die(f"the CLI of {a.args[0]} is gone: {old}")
        else: old = find_cli(a.args[0])
    jobs = {}
    for c in cases:
        k = c["name"]
        if old:
            if c.get("kind") == "saved": pass                          # one run: old saves, new opens
            elif known.get(k, {}).get("sha") != sha(c): jobs["old", k] = lambda c=c: run_case(old, c, a.timeout)
        jobs["new", k] = lambda c=c: run_case(old, c, a.timeout, new) if old and c.get("kind") == "saved" else run_case(new, c, a.timeout)
    R = all_runs(jobs, a.jobs); N = {c["name"]: R["new", c["name"]] for c in cases}
    O = {c["name"]: R.get(("old", c["name"]), known.get(c["name"])) or N[c["name"]] for c in cases} if old else {}
    for c in cases if old else ():                                       # a slow one is timed again, alone, before it is called slow
        k = c["name"]
        if c.get("kind") != "saved" and slow(O[k], N[k]):
            O[k]["t"] = min(O[k]["t"], run_case(old, c, a.timeout)["t"]); N[k]["t"] = min(N[k]["t"], run_case(new, c, a.timeout)["t"])
    bad, count, lines, reworded = 0, collections.Counter(), [], collections.defaultdict(list)
    for c in cases:
        k, n, allow = c["name"], N[c["name"]], c.get("allow") or {}; notes = []; flag = False
        def problem(what, text):
            nonlocal flag
            r = allow.get(what); notes.append(f"{what}: {text}"+(f" [allowed: {r}]" if r else "")); flag = flag or not r; count[what+(" (allowed)" if r else "")] += 1
        if old:
            cl, text = sort_case(c, O[k], n)
            if cl == "newly refused" and (c.get("want") or {}).get("refused"): allow = dict({"newly refused": "refused by hand value"}, **allow)
            if cl in ("newly refused", "hangs or crashes"): problem(cl, text)
            elif cl == "both refuse" and text and not a.all: count[cl] += 1; reworded[digits(text)].append((k, text))
            else: count[cl] += 1; notes += [f"{cl}: {text}" if text else cl] if text or cl not in ("same", "both refuse") else []
            if slow(O[k], n): count["slower"] += 1; notes.append(f"slower: {O[k]['t']:.2f} -> {n['t']:.2f} s")
        else:
            cl = n["s"]; count[cl] += 1
            if cl in ("timeout", "crash"): problem("hangs or crashes", n["why"])
        if c.get("kind") == "saved":
            if not old and (n["s"] != "ok" and not n.get("unsaved") or saved_note(n)): problem("variant", saved_note(n) or n["why"])
        else:
            h = by_hand(c, n); b = next((x for x in cases if x["name"] == c.get("of")), None)
            if h and b and by_hand(b, N[b["name"]]) and not against_case(c, n, N[b["name"]]): h = ""       # said once, at the case itself
            if h and n["s"] == "ok" or h and not flag and not allow.get(cl): problem("by hand", h+(" (the old one too)" if old and by_hand(c, O[k]) else ""))
        if c.get("of") in N:
            d = against_case(c, n, N[c["of"]])
            if d and old:
                was = against_case(c, O[k], O[c["of"]]); notes.append("variant: "+d+(" (the old one too)" if was else "")); count["variant disagrees"] += 1
            elif d: problem("variant", d)
        bad += flag
        if notes or a.all or not old and not kinds: lines.append((flag, f"{'BAD ' if flag else '    '}{k}: "+(" || ".join(notes) or ("ok" if n["s"] == "ok" or c.get("want") else n["s"]))+(f"\n         {brief(n)}" if not old or a.all else "")))
    for _, l in sorted(lines, key=lambda x: not x[0]): print(l)
    if reworded: print("Both refuse, the new one with other words:")
    for g in reworded.values(): print(f"    {len(g)}, such as {g[0][0]}: {g[0][1]}")
    if skipped:
        by = collections.defaultdict(list); [by[(n.rsplit("~", 1)[1], w)].append(n) for n, w in skipped]
        print("Variants not made:"); [print(f"    {k}, {len(v)}: {w}") for (k, w), v in sorted(by.items())]
    if a.json: json.dump({"cli": new, "results": {c["name"]: dict(N[c["name"]], sha=sha(c)) for c in cases if c.get("kind") != "saved"}, "old": O}, open(a.json, "w"))
    order = ["same", "different result", "silent difference", "newly built", "newly refused", "slower"]
    if old: print(f"old {old}\nnew {new}"); [count.setdefault(k, 0) for k in order]
    idle = sum(N[c["name"]]["s"] != "ok" and not (c.get("want") or {}).get("refused") for c in cases)
    print(f"{len(cases)} cases in {time.time()-t0:.0f} s, {a.jobs} at a time: "+", ".join(f"{k} {count[k]}" for k in sorted(count, key=lambda k: order.index(k) if k in order else 9)))
    if idle: print(f"{idle} do not build with the new CLI")
    print("PROBLEMS" if bad else "no problems", bad or ""); return 1 if bad else 0


if __name__ == "__main__":
    try: sys.exit(main())
    except BrokenPipeError: sys.exit(1)

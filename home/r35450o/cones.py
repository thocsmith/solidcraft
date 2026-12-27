"""Offsets of a cone's side lines by the CLI, checked against values worked out here (standard library only).
usage: cones.py CLI [straight|surface] [N] [--expect-refused] [--coarse] [--gaps-known FILE]
--coarse: tolerances 100 times larger. --gaps-known: a hole is a failure only where FILE (another CLI's output) has none.
Cone of slant radii rho about its tip: a point Q of the offset at distance d from the point at rho0 of the side line has
rho = sqrt(rho0^2 + d^2): in a straight line since (Q - P) is square to the line, along the face since the unrolled geodesic is.
Straight: |Q - line| = d. Along: Q's angle round the axis is atan(d / rho0) / sin(half angle)."""
import json, math, os, random, subprocess, sys, tempfile, zipfile, collections
from concurrent.futures import ThreadPoolExecutor

def bspline(c, t):
    k, P = c["knots"], c["points"]; p = len(k) - len(P) - 1; W = c.get("weights") or [1.0] * len(P)
    n = len(P); i = p
    while i < n - 1 and t >= k[i + 1]: i += 1
    d = [[x * W[j] for x in P[j]] + [W[j]] for j in range(i - p, i + 1)]
    for r in range(1, p + 1):
        for j in range(p, r - 1, -1):
            a0, a1 = k[i - p + j], k[i + 1 + j - r]; a = (t - a0) / (a1 - a0) if a1 > a0 else 0.0
            d[j] = [(1 - a) * x + a * y for x, y in zip(d[j - 1], d[j])]
    return [x / d[p][3] for x in d[p][:3]]

def cases(n):
    rnd = random.Random(20261227); out = []
    fixed = [(31.221, 15.6105, 48.188, 2.8, 3.1221, 1e-3), (176.634, 88.317, 439.463, 4.4, 69.7172, 1e-2)]
    for f in fixed:
        for end in (0, 1): out.append(f + (end,))
    while len(out) < n:
        R = 10 ** rnd.uniform(math.log10(5), math.log10(400)); r1 = R * rnd.choice([0.3, 0.5, 0.8, 1.4]); h = R * rnd.uniform(0.8, 2.6)
        turn = rnd.uniform(1.5, 6.0); d = R * rnd.uniform(0.05, 0.42); tol = rnd.choice([5e-4, 1e-3, 2e-3, 5e-3, 1e-2])
        out.append((R, r1, h, turn, d, tol, rnd.randrange(2)))
    return out

def one(cli, measure, c):
    R, r1, h, turn, d, tol, end = c
    sl = math.hypot(R - r1, h); sa, ca = abs(R - r1) / sl, h / sl
    ya = R * h / (R - r1)                                       # the tip, on the axis
    s = 1.0 if ya > 0 else -1.0
    th = turn if end else 0.0
    line = (sa * math.cos(th), -s * ca, sa * math.sin(th))      # the side line from the tip
    mid = [(R + r1) / 2 * math.cos(th), h / 2, (R + r1) / 2 * math.sin(th)]
    half = turn / 2; on = [(R + r1) / 2 * math.cos(half), h / 2, (R + r1) / 2 * math.sin(half)]
    lo, hi = min(R, r1) / sa, max(R, r1) / sa
    # is there room at every station whose point does not leave the wide end?
    def turned(rho0):
        if measure == "surface": return math.atan(d / rho0) / sa
        q = (rho0 / math.hypot(rho0, d) - ca * ca) / (sa * sa)
        return math.acos(q) if q >= -1 else math.inf
    if max(turned(lo), turned(hi)) > min(turn, math.pi if measure == "straight" else turn) - 0.05: return "no room", None
    call = {"face": on, "body": "K", "from": {"edge": mid}, "distance": d, "tolerance": tol}
    if measure != "surface": call["measure"] = measure
    cmds = [("sketch.create", {"plane": "XY", "name": "P"}), ("sketch.line", {"points": [[R, 0], [r1, h]]}), ("sketch.finish", {}),
            ("surface.revolve", {"sketch": "P", "curves": ["l1"], "axis": "Y", "angle": math.degrees(turn), "body_name": "K"}),
            ("sketch.create3d", {"name": "C"}), ("surface.offset_curve", call), ("sketch.finish", {})]
    with tempfile.TemporaryDirectory() as t:
        f, o = os.path.join(t, "c.json"), os.path.join(t, "o.sc")
        json.dump({"commands": [{"command": a, "params": b} for a, b in cmds]}, open(f, "w"))
        r = subprocess.run([cli, "run", f, "--param-check", "strict", "--save", o, "--quiet"], capture_output=True, text=True, timeout=600)
        if r.returncode: return "refused", (r.stderr + r.stdout).strip().split("\n")[-1][:260]
        doc = json.loads(zipfile.ZipFile(o).read("document.json"))
    pieces = []
    def walk(x):
        if isinstance(x, dict):
            if isinstance(x.get("exact"), list) and x["exact"] and isinstance(x["exact"][0], dict) and "curve" in x["exact"][0]: pieces.extend(x["exact"])
            for v in x.values(): walk(v)
        elif isinstance(x, list):
            for v in x: walk(v)
    walk(doc)
    if not pieces: return "unread", None
    worst = 0.0; rhos = []; tips = []
    for p in pieces:
        c1 = p["curve"]; c1 = c1.get("BSpline") or c1.get("bspline") or c1.get("Bspline") or c1; a, b = p["interval"]
        if "knots" not in c1: return "unread", json.dumps(p)[:700]
        tips.append((bspline(c1, a), bspline(c1, b)))
        for i in range(201):
            q = bspline(c1, a + (b - a) * i / 200); v = [q[0], q[1] - ya, q[2]]
            rho = math.sqrt(sum(x * x for x in v)); al = sum(x * y for x, y in zip(v, line)); rhos.append(rho)
            worst = max(worst, abs(math.hypot(q[0], q[2]) - (R + (r1 - R) * q[1] / h)))      # on the cone
            if measure == "straight": worst = max(worst, abs(math.sqrt(max(rho * rho - al * al, 0)) - d))
            else:
                ang = math.atan2(q[2], q[0]) % math.tau; ang = abs(ang - th) if end else ang
                worst = max(worst, abs(ang * sa - math.atan(d / math.sqrt(max(rho * rho - d * d, 1e-300)))) * rho)
    ends = max(abs(min(rhos) - math.hypot(lo, d)), abs(max(rhos) - hi))
    gaps = [math.dist(x[1], y[0]) for x, y in zip(tips, tips[1:])]
    if any(g > 1e-6 for g in gaps): return "gaps", gaps
    return ("made" if worst <= 2 * tol and ends <= 5 * tol else "WRONG"), (worst / tol, ends / tol)

if __name__ == "__main__":
    cli = os.path.expanduser(sys.argv[1]); measure = sys.argv[2] if len(sys.argv) > 2 else "straight"; n = int(sys.argv[3]) if len(sys.argv) > 3 else 300
    cs = cases(n)
    if '--coarse' in sys.argv: cs = [c[:5] + (c[5] * 100,) + c[6:] for c in cs]
    known = open(os.path.expanduser(sys.argv[sys.argv.index('--gaps-known') + 1])).read() if '--gaps-known' in sys.argv else ''
    with ThreadPoolExecutor(max(1, (os.cpu_count() or 2) // 2)) as ex: got = list(ex.map(lambda c: one(cli, measure, c), cs))
    count = collections.Counter(g[0] for g in got); print(measure, dict(count))
    by = collections.Counter((c[5], g[0]) for c, g in zip(cs, got) if g[0] != "no room")
    for k in sorted(by): print("  tolerance %g: %s %d" % (k[0], k[1], by[k]))
    print("reasons:", dict(collections.Counter(g[1] if g[0] == "refused" else "" for g in got)))
    made = [g[1] for g in got if g[0] == "made"]
    if made: print("worst point off / tolerance %.2f, worst end off / tolerance %.2f" % (max(m[0] for m in made), max(m[1] for m in made)))
    for c, g in zip(cs, got):
        if g[0] not in ("made", "no room"): print("  ", (g, c))
    same = sum(1 for c, g in zip(cs, got) if g[0] == 'gaps' and str((g, c)) in known)
    if known: print('holes that the other CLI has too, to the last digit: %d' % same)
    bad = sum(v for k, v in count.items() if k not in ("made", "no room")) - same
    if "--expect-refused" in sys.argv: sys.exit(0 if count["refused"] else 1)
    sys.exit(1 if bad or not made else 0)

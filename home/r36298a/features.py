"""One function per feature: (sheet, rng, size, signs) -> dict(commands, value (the parameter D, mm), want (area or None), no (why no value), tol, axes,
and, where they fit: again(d) (the commands with another distance), other (another distance, its area), next (commands, the volume they must give))."""
import math, re
import sheets
from sheets import cmd, unit, poly, ids
from outline import Arc, Line, Spline

AT = {"middle": .5, "a quarter in": .25, "near an end": .03, "at an end": 0.0, "0.7": .7}


def extend(s, rng, size, signs):
    names = list(s.edges); many = rng.random() < .2 and len(names) > 1; picked = rng.sample(names, 2) if many else [rng.choice(names)]
    whole = s.loops and rng.random() < .3
    if whole: picked = [k for k in rng.choice(s.loops) if k in s.edges]; many = False
    where = rng.choice([k for k in AT if k != "at an end" or s.edges[picked[0]].kind in ("circle", "ellipse", "closed spline")])   # a corner belongs to two edges
    share = rng.choice([.0005, .02, .1, .3, .8]); sign = rng.choice([1, -1]) if signs == "both" else -1 if signs == "-" else 1; d = sign*share*size
    twice = not many and not whole and rng.random() < .06; mode = rng.choice(["natural", "natural", "tangent", "curvature"]) if s.face == "plane" or s.face.startswith("extruded") else "natural"
    points = [s.edges[k].at(AT[where]) for k in picked]+([s.edges[picked[0]].at(.8)] if twice else [])
    go = lambda e: [cmd("surface.extend", body=s.body, edges=points, distance=e, **({} if mode == "natural" else {"mode": mode}))]
    want, no = s.move({k: d for k in picked}); o = s.move({k: d*.7 for k in picked})[0]; L = sum(s.edges[k].length for k in picked)
    out = dict(commands=go("D"), value=d, want=want, no=no, tol=2e-6*(want or 1)+2e-5*L*abs(d)+1e-4*min(1, size)*L*.1, again=lambda e: go(e), other=(d*.7, o) if o else None,
               axes=dict(edge=s.edges[picked[0]].kind+(" and another" if many else ""), pick=where, picks="two on one edge" if twice else "a whole loop" if whole else "two edges" if many else "one", share=share, sign="+" if d > 0 else "-", mode=mode))
    if s.face == "plane" and want: t = size/50; out["next"] = ([cmd("surface.thicken", bodies=[s.body], thickness=t), cmd("inspect.measure")], want*t)
    return out


def offset_curve(s, rng, size, signs, straight=False):
    """Offset Curve from an edge into its face: is it made wherever it fits, and does it end where it should? The tolerance runs over five orders."""
    k = rng.choice(list(s.edges)); tol = min(rng.choice([.05, .01, .002, .001, .0005, .0001]), size/100); share = rng.choice([.005, .05, .1, .15, .3]); d = share*size; at = s.inner(k, d, straight); pick = rng.choice([.5, .2, .9]); by = rng.random() < .3
    go = lambda e, **extra: [cmd("sketch.create3d", name="O"), cmd("surface.offset_curve", face=at[0], body=s.body, **{"from": {"edge": s.edges[k].at(pick)}}, distance=e, tolerance=tol, **extra), cmd("sketch.finish"), cmd("sketch.inspect", sketch="O")]
    out = dict(value=d, no=None, tol=3*tol+1e-6*size, axes=dict(edge=s.edges[k].kind, tolerance=tol, share=share, measure="straight" if straight else "surface"))
    if at[0] is None: return dict(out, commands=[], want=None, no=at[1], skip=True)
    def read(r):
        """The two ends of what was made. Pieces are chained; how many there were goes into the report's axes."""
        w = next((x["wires"] for x in reversed(r["res"]) if isinstance(x, dict) and "links" in x), []); w = [w for w in w if isinstance(w, dict)]
        out["axes"]["pieces"] = "one" if len(w) == 1 else "several"
        P = [p for x in w for p in (x["start"], x["end"])]; free = [p for i, p in enumerate(P) if all(math.dist(p, q) > 2*tol for j, q in enumerate(P) if j != i)]
        if at[1] is None: return "closed" if w and not free else "nothing" if not w else f"{len(w)} pieces with {len(free)} free ends"
        return free if len(free) == 2 else "closed" if w and not free else f"{len(w)} pieces with {len(free)} free ends"
    extra = {"measure": "straight"} if straight else {}
    if at[1] == "both ways alike": return dict(out, commands=go(round(d, 9), **extra), want=None, read=read, ref=go(round(d, 9)))
    if straight and by:         # the distance as an expression, then another value
        e = s.inner(k, d*.8, straight)
        if e[0] is not None: return dict(out, commands=go("D", **extra), want=at[1] or "closed", read=read, follow=(d*.8, e[1] or "closed"), after=[cmd("sketch.inspect", sketch="O")])
    return dict(out, commands=go(round(d, 9), **extra), want=at[1] or "closed", read=read)


def straight(s, rng, size, signs): return offset_curve(s, rng, size, signs, True)


def add(p, *vs):
    """p + sum of k v."""
    p = list(p)
    for k, v in vs: p = [a+k*b for a, b in zip(p, v)]
    return p


def cross(a, b): return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]
def dot(a, b): return sum(x*y for x, y in zip(a, b))


def root(f, a, b):
    fa = f(a)
    for _ in range(60):
        m = (a+b)/2; g = f(m)
        if (g > 0) == (fa > 0): a, fa = m, g
        else: b = m
    return (a+b)/2


def up_to_value(s, k, d, f):
    """The area with edge k carried on to the plane through the point of the carried-on surface d (along it) from the edge's point at share f, square to the direction there.
    (area, None), (None, why no value) or ("refused", why)."""
    o = s.of; b = o.get("base"); far = "refused", "more than a quarter turn"
    if s.face == "plane": return s.move({k: d}) if s.edges[k].kind == "line" else (None, "a curved edge")
    if b == "extruded":
        if k in ("top", "foot"): return s.move({k: d})
        if o["c"].kind != "arc": return None, "no closed form"
        return far if d/o["c"].r >= math.pi/2 else s.move({k: d})
    if b == "ring": return None, "no closed form"
    if k in ("start", "end"):
        # up to a target the rims run on as the surface's own circles (a distance carries them on along geodesics), and the plane is parallel to the side's own, h off
        if b == "ball":
            R, e = o["R"], o["a"]+f*(o["b"]-o["a"]); D = d/(R*math.cos(e)); h = R*math.cos(e)*math.sin(D); r = lambda t: R*math.cos(t); lo, hi, m = o["a"], o["b"], lambda t: R*r(t)
        else: D = d/((o["slant"]-f*o["l"])*o["sin"]); r = lambda q: q*o["sin"]; hi = o["slant"]; lo = hi-o["l"]; h = r(hi-f*o["l"])*math.sin(D); m = r
        if D >= math.pi/2: return far
        if min(r(lo), r(hi)) <= h*1.0001: return "refused", "the plane passes one end of the side"
        if o["w"]+math.asin(h/min(r(lo), r(hi))) > math.tau*.98: return None, "a full turn"
        return s.area+sheets.integral(lambda t: m(t)*math.asin(h/r(t)), lo, hi, 100), None
    w, p0 = o["w"], f*o["w"]; n = 400
    if b == "cone":
        sn, P0 = o["sin"], o["slant"]; e = P0 if k == "low" else P0-o["l"]; q = e+d if k == "low" else e-d
        if q <= 0: return None, "past the apex"
        r = [q/(1-sn*sn+sn*sn*math.cos(w*(i+.5)/n-p0)) for i in range(n)]
        if any(x <= 0 or (x < e if k == "low" else x > e) for x in r): return None, "the plane cuts the sheet"
        if max(r) > 20*e: return None, "too far"
        return s.area+sum(sn*abs(x*x-e*e)/2 for x in r)*w/n, None
    R, sg = o["R"], 1 if k == "high" else -1; e = sg*(o["b"] if k == "high" else o["a"]); D = d/R; v = 0
    if D >= math.pi/2: return far
    if e+D >= math.pi/2*.98: return None, "past a pole"
    for i in range(n):
        A, B = math.cos(e), -math.sin(e)*math.cos(w*(i+.5)/n-p0); H = math.hypot(A, B)
        if math.sin(D) > H: return None, "the plane passes the ball there"
        t = math.asin(math.sin(D)/H)-math.atan2(B, A)
        if t <= e or t >= math.pi/2*.98: return None, "the plane cuts the sheet"
        v += R*R*(math.sin(t)-math.sin(e))*w/n
    return s.area+v, None


def on_surface(s, k, d, f):
    """The point d along the carried-on surface from the edge's point at share f, square to the edge there (along the latitude on a ball), and the surface's normal there."""
    o = s.of; b = o.get("base"); at, out = s.edges[k].at(f), s.edges[k].out(f)
    if k in ("start", "end") and (b in ("cone", "ball") or b == "extruded" and o["c"].kind == "arc"):
        q = add(at, (-1, s.F0)); q = add(q, (-dot(q, s.axis), s.axis)); r = math.sqrt(dot(q, q)); a = d/r; q = [x/r for x in q]
        p = add(at, (r*math.sin(a), out), (r*(math.cos(a)-1), q))
        if b == "ball": return p, [x/o["R"] for x in add(p, (-1, s.F0))], (o["R"], a)
        return p, add([0, 0, 0], (math.cos(a), q), (math.sin(a), out)), (r, a)
    if b == "ball" and k in ("low", "high"):
        c0 = s.F0; R = o["R"]; rad = [x/R for x in add(at, (-1, c0))]; a = d/R
        return add(at, (R*math.sin(a), out), (R*(math.cos(a)-1), rad)), add([0, 0, 0], (math.cos(a), rad), (math.sin(a), out)), (R, a)
    return add(at, (d, out)), None, None


def up_to(s, rng, size, signs):
    """Up to a point or a vertex: on the carried-on surface, off it, beside the edge's span, behind or on the edge."""
    if s.face != "plane" and not s.of: return dict(commands=[], value=1, want=None, tol=0, axes={}, skip=True)
    k = rng.choice(list(s.edges)); E = s.edges[k]; f = rng.choice([.5, .25, .03, .7, .97]); d = rng.choice([.0005, .02, .1, .3, .8])*size
    curved = s.face != "plane"; flat_run = not curved or k in ("top", "foot", "low", "high") and s.of["base"] in ("extruded", "cone")
    mode = rng.choice(["natural", "natural", "tangent", "curvature"]) if s.face == "plane" or s.face.startswith("extruded") else "natural"
    strip = E.kind == "line" and s.face == "plane" and rng.random() < .15; beta = rng.choice([0, 30, -50]) if strip else 0
    how = rng.choice(["on it", "on it", "on it", "off it", "beside", "behind", "on the edge"]) if E.kind in ("line", "side") or curved else rng.choice(["on it", "on it", "off it", "on the edge"])
    if how == "beside" and not (E.kind in ("line", "side") and (s.face == "plane")): how = "on it"
    v = lambda d: up_to_value(s, k, d, f) if not E.kind.startswith("hole") else ("refused", "a hole's edge")
    want, no = v(d); P, N, r = on_surface(s, k, d, f); say = None
    if strip and want not in (None, "refused"): want = s.area+E.length*d*math.cos(math.radians(beta))
    if curved and mode != "natural" and k in ("start", "end") and s.of["c"].kind == "arc":
        want, no = (s.area+s.of["c"].r*math.sin(d/s.of["c"].r)*s.of["h"], None) if mode == "tangent" and d/s.of["c"].r < 1.5 else (None, "past a quarter turn, or a curvature run-off"); how = "on it"; say = "some" if mode == "tangent" and d/size > .01 else say
    out = E.out(f); aside = add(E.at(f+1e-4), (-1, E.at(f-1e-4))); l = math.sqrt(dot(aside, aside)); aside = [x/l for x in aside]; up = N or cross(out, aside)
    lift = rng.choice([.001, .05, .3])*size*rng.choice([1, -1])
    if how == "off it":
        if N is None: P = add(P, (lift, up)); say = "some" if curved else None
        else:                                                       # off a turning surface: along its normal, so the plane goes on to another place
            R, a = r; lift = max(-.3*R, min(.3*R, lift)); P = add(P, (lift, up)); q = (1+lift/R)*math.sin(a)
            if q >= 1 or a >= math.pi/2: want, no = None, "the plane passes the surface"
            else: want, no = v(math.asin(q)*d/a)
            say = "some"
    elif how == "beside": P = add(P, (rng.choice([-1.2, 1.3])*E.length, aside))
    elif how == "behind": P = add(E.at(f), (-.1*min(size, E.length), out)); want, no = "refused", "behind"
    elif how == "on the edge": P = E.at(f); want, no = "refused", "on the edge"
    by = rng.choice(["point", "point", "vertex"]) if want != "refused" else "point"; base = {"mode": mode} if mode != "natural" else {}
    if strip: base = dict(mode="law", **({"angle": beta} if beta else {}))
    ext = lambda u: [cmd("surface.extend", body=s.body, edges=[E.at(f)], up_to=u, **base)]
    ax = dict(edge=E.kind, pick=f, share=d/size, how=how, by=by, mode="law" if strip else mode)
    if by == "vertex":
        c = .2*size; y = up if abs(dot(up, out)) < .99 else aside; y = add(y, (-dot(y, out), out)); y = [a/math.sqrt(dot(y, y)) for a in y]; x = cross(y, out); B = add(P, (-c-d, out)); t = rng.uniform(.1, 6)
        x, y = add([0]*3, (math.cos(t), x), (math.sin(t), y)), add([0]*3, (-math.sin(t), x), (math.cos(t), y))
        block = [cmd("sketch.create", name="B", plane=dict(origin=B, x_dir=x, y_dir=y)), cmd("sketch.line", points=[[0, 0], [c, .1*c], [.3*c, c]], closed=True), cmd("sketch.finish"), cmd("solid.extrude", sketch="B", distance=f"D + {c:.12g} mm", body_name="Block")]
        comm = block+ext(dict(body="Block", vertex=P))
    else: comm = ext(dict(point=P))
    res = dict(commands=comm, value=d, want=want, no=no, tol=2e-6*s.area+3e-5*E.length*d+1e-5*min(1, size)*E.length, axes=ax, say=say, edge=k, outdir=out)
    if want is None and not strip: res["ref"] = ext(dict(origin=P, normal=out))
    if by == "vertex" and want not in (None, "refused") and how != "off it":
        e = d*.7; o = v(e)[0]
        if strip and o not in (None, "refused"): o = s.area+E.length*e*math.cos(math.radians(beta))
        if o not in (None, "refused") and N is None: res["follow"] = (e, o)
    return res


def fin(s_, rng, size, signs):
    """#40320: a flat sheet standing on another, trimmed to it, its side extended: the note must give the gap that opens beside the new stretch, and be silent where none does."""
    F = s_.F; r = lambda a, b: rng.uniform(a, b); S = size; kind = rng.choice(["cylinder", "cylinder", "ball", "cone", "spline", "plane"]); tau = rng.choice([0, 0, r(.2, 1.3), math.pi/2]); inner = rng.random() < .3
    lean = rng.choice([0, 0, r(-.4, .4)]); l1, l2 = S*r(.1, .3), S*r(.1, .3); top = S*r(.2, .5); share = rng.choice([.0005, .02, .1, .3, .8]); d = share*S; wide = rng.random() < .8
    if kind == "cylinder":
        R = S*r(.6, 2); A = 2.6 if wide else math.asin(min(1, (l2+.05*S)/R))+r(.02, .1); H = 6*S if wide else 1.6*S; c = Arc((0, 0), R, -2.6, A); make = [cmd("surface.extrude", sketch="K", curves=["a1"], distance=H, body_name="B")]; curves = [c]
        p0, n0, t1, t2 = [R, 0, H/2], [1, 0, 0], [0, 1, 0], [0, 0, 1]
        g = lambda p: math.hypot(p[0], p[1])-R; grad = lambda p: [p[0], p[1], 0]; within = lambda p: -2.6 < math.atan2(p[1], p[0]) < A and 0 < p[2] < H
    elif kind == "plane":
        W = 4*S if wide else l2+S*r(.01, .2); curves = poly((-W, -W), (W, -W), (W, W), (-W, W)); make = [cmd("surface.patch", sketch="K", body_name="B")]
        p0, n0, t1, t2 = [0, 0, 0], [0, 0, 1], [1, 0, 0], [0, 1, 0]; g = lambda p: p[2]; grad = lambda p: [0, 0, 1]; within = lambda p: abs(p[0]) < W and abs(p[1]) < W
    elif kind == "spline":
        c = Spline([(-2.5*S, r(-.3, .3)*S), (-1.5*S, r(-.3, .3)*S), (-.6*S, r(-.2, .2)*S), (.2*S, r(-.2, .2)*S), (S, r(-.3, .3)*S), (1.8*S, r(-.3, .3)*S), (2.6*S, r(-.3, .3)*S)]); H = 6*S; curves = [c]
        make = [cmd("surface.extrude", sketch="K", curves=["s1"], distance=H, body_name="B")]; TT = [c.a+(c.b-c.a)*i/120 for i in range(121)]; Q = [c.p(t) for t in TT]
        def foot(p):
            i = min(range(121), key=lambda i: (Q[i][0]-p[0])**2+(Q[i][1]-p[1])**2); a, b = TT[max(0, i-1)], TT[min(120, i+1)]
            h = lambda t: (lambda q, v: (p[0]-q[0])*v[0]+(p[1]-q[1])*v[1])(*c.pdd(t)[:2]); return TT[i] if h(a)*h(b) > 0 else root(h, a, b)
        def g(p): t = foot(p); (x, y), (u, v), _ = c.pdd(t); return ((p[1]-y)*u-(p[0]-x)*v)/math.hypot(u, v)
        def grad(p): u, v = c.pdd(foot(p))[1]; return [-v, u, 0]
        within = lambda p: c.a+1e-6 < foot(p) < c.b-1e-6 and 0 < p[2] < H
        m = c.pdd(root(lambda t: c.p(t)[0], c.a, c.b)); p0 = [*m[0], H/2]; n0, t1, t2 = unit([-m[1][1], m[1][0], 0]), unit([*m[1], 0]), [0, 0, 1]
    else:
        w = 5.2
        if kind == "ball": R = S*r(1, 2.5); c = Arc((0, 0), R, -1.2, 1.2); q0 = R; g = lambda p: math.sqrt(dot(p, p))-R; grad = lambda p: p; lat = lambda p: abs(math.asin(max(-1, min(1, p[1]/math.sqrt(dot(p, p)))))) < 1.2; n_ = (1, 0); hy = 0
        else:
            r0, r1, hh = S*r(2, 3), S*r(.8, 1.4), 3*S; c = Line((r0, 0), (r1, hh)); q0 = (r0+r1)/2; hy = hh/2; n_ = unit([hh, r0-r1]); g = lambda p: (math.hypot(p[0], p[2])-r0)*n_[0]+p[1]*n_[1]
            grad = lambda p: (lambda k: [n_[0]*p[0]/k, n_[1], n_[0]*p[2]/k])(math.hypot(p[0], p[2])); lat = lambda p: 0 < ((math.hypot(p[0], p[2])-r0)*(r1-r0)+p[1]*hh)/(hh*hh+(r0-r1)**2) < 1
        k = 2.6; C, N = math.cos(k), math.sin(k); p0, n0, t1, t2 = [q0*C, hy, q0*N], [n_[0]*C, n_[1], n_[0]*N], [-N, 0, C], unit([-n_[1]*C, n_[0], -n_[1]*N])
        within = lambda p: lat(p) and 0 < math.atan2(p[2], p[0]) % math.tau < w; curves = [c]
        make = [cmd("surface.revolve", sketch="K", curves=ids([c]), axis=dict(origin=F.p([0, 0, 0]), dir=F.d([0, 1, 0])), angle=f"{math.degrees(w):.12g} deg", body_name="B")]
    base = sheets.sketch(F, curves)+make; nf = [-x for x in n0] if inner else n0; x = add([0]*3, (math.cos(tau), t1), (math.sin(tau), t2)); at = lambda u, v: add(p0, (u, x), (v, nf)); deep = .9*S
    if inner and kind != "plane": top = min(top, .4*S)
    s1, s2 = 0, math.tan(lean); O = [(-l1, -deep), (l2-s2*deep, -deep), (l2+s2*top, top), (-l1, top)]                   # the side at l2 leans
    base += [cmd("sketch.create", name="L", plane=dict(origin=F.p(p0), x_dir=F.d(x), y_dir=F.d(nf))), cmd("sketch.line", points=[list(p) for p in O], closed=True), cmd("sketch.finish"), cmd("surface.patch", sketch="L", body_name="S")]
    out = dict(value=d, want=None, no="", tol=0, axes=dict(base=kind, turned=("across" if tau == 0 else "along" if tau == math.pi/2 else "slanting"), inner=inner, lean=round(lean, 1), share=share, reach="wide" if wide else "ends", edge="side"), base=base, skip=False)
    V = [-deep+(top+deep)*i/80 for i in range(81)]; gr, gl = [g(at(l2+s2*v, v)) for v in V], [g(at(-l1, v)) for v in V]
    cr = [root(lambda v: g(at(l2+s2*v, v)), V[i], V[i+1]) for i in range(80) if gr[i]*gr[i+1] < 0]; cl = [i for i in range(80) if gl[i]*gl[i+1] < 0]
    if len(cr) != 1 or len(cl) != 1 or not within(at(l2+s2*cr[0], cr[0])): return dict(out, commands=[], skip=True)
    vc = cr[0]; uc = l2+s2*vc; C = at(uc, vc); nfin = cross(x, nf); T = unit(cross(nfin, grad(C))); T = T if dot(T, x) > 0 else [-q for q in T]
    lx, ly = math.cos(lean), -math.sin(lean); o = add([0]*3, (lx, x), (ly, nf)); e = d/dot(T, o)                             # the side's own outward direction, in the fin
    if e <= 0 or e > 5*S: return dict(out, commands=[], skip=True)
    P = [add(C, (e*i/100, T)) for i in range(101)]; I = [within(p) for p in P]; G = [abs(g(p)) for p in P]; gap = max([a for a, i in zip(G, I) if i], default=0); out["axes"]["over"] = "all the way" if all(I) else "partly" if any(I[1:]) else "past its end"
    trim = cmd("surface.trim", body="S", tool=dict(body="B"), keep=F.p(at(0, .9*top))); second = rng.random() < .25; edges = [F.p(at(l2+s2*(vc+top)/2, (vc+top)/2))]; pick = rng.choice(["side"]*5+["top"])
    if pick == "top": edges = [F.p(at((l2+s2*top-l1)/2, top))]; gap = 0
    out["axes"]["edge"] = pick; out["axes"]["place_"] = "x"; other = sheets.sketch(F, [Arc((0, 0), S*.3, 0, math.tau)], 9*S)+[cmd("surface.patch", sketch="K2", body_name="Else")] if second else []
    for c_ in other:
        if c_["command"] == "sketch.create": c_["params"]["name"] = "K2"
    def read(res):
        W = [m for w_ in res["warn"] for m in re.findall(r"at \[([^\]]+)\] it is ([\d.eE+-]+) mm away", w_)]; out["note"] = W; out["gap"] = gap; return [max((float(b) for a, b in W), default=0.0)]
    q = [(uc, vc), (uc+e*dot(T, x), vc+e*dot(T, nf)), (l2+s2*top+d/lx, top), (l2+s2*top, top)]; more = abs(sum(a[0]*b[1]-a[1]*b[0] for a, b in zip(q, q[1:]+q[:1])))/2 if pick == "side" else None
    end = F.p(P[max(range(101), key=lambda i: G[i] if I[i] else -1)]); out["end"] = end
    ext = [cmd("surface.extend", body="S", edges=edges, distance="D")]
    return dict(out, base=base+other+[trim], commands=ext, gap=gap, read_gap=read, end=end, corner=F.p(C), more=more)


FEATURES = {"extend": extend, "offset_curve": offset_curve, "up_to": up_to, "fin": fin, "straight": straight}

"""Sheets whose areas and edges are known in closed form, placed anywhere. sheet(kind, size, rng, frame) -> Sheet; KINDS lists the kinds.

A Sheet has `commands`, `body`, `area`, `split` (the kernel keeps an edge in several pieces) and `edges`: name -> Edge(kind, at, length).
at(f) is the point at the share f of the edge, in the world. sheet.move({edge: distance}) -> (area, None) or (None, why there is no plain answer).
"""
import math
import outline
from outline import Line, Arc, Conic, Spline, Param, area as area_of, moved, holed, integral

TAU = 2*math.pi


def cmd(command, **params): return {"command": command, "params": params}


class Frame:
    def __init__(s, turn=None, t=(0, 0, 0)):
        s.t = t; s.R = turn or [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
    def d(s, v): return [sum(r[i]*v[i] for i in range(3)) for r in s.R]
    def p(s, v): return [a+b for a, b in zip(s.d(v), s.t)]


class Edge:
    out = None      # out(f): the direction the sheet leaves this edge in, there
    def __init__(s, kind, at, length): s.kind, s.at, s.length = kind, at, length


def unit(v): l = math.sqrt(sum(x*x for x in v)); return [x/l for x in v]


class Sheet:
    def __init__(s, kind, face, commands, area, edges, move): s.kind, s.face, s.commands, s.area, s.edges, s._move, s.body = kind, face, commands, area, edges, move, "S"
    def move(s, by): return s._move(by)
    def inner(s, edge, d, straight=False):
        """The curve at distance d from an edge, into the sheet: (a point of the face beside it, its two ends or None on a closed one), or (None, why)."""
        return s._inner(edge, d, straight) if s._inner else (None, "no closed form")
    _inner = None; loops = None; of = {}


ID = dict(line="l", arc="a", circle="c", ellipse="e", conic="n", spline="s", **{"closed spline": "s"})


def ids(curves):
    """The ids the sketcher gives them, drawn in this order."""
    out = []
    for c in curves: out.append(ID[c.kind]+str(1+sum(x[0] == ID[c.kind] for x in out)))
    return out


def draw(curves):
    out = []
    for c in curves:
        P = lambda t: list(c.p(t))
        if c.kind == "line": out.append(cmd("sketch.line", points=[P(0), P(1)], closed=False))
        elif c.kind == "arc": out.append(cmd("sketch.arc.three_point", start=P(0), through=P(.5), end=P(1)))
        elif c.kind == "circle": out.append(cmd("sketch.circle.center", center=list(c.c), radius=c.r))
        elif c.kind == "ellipse": out.append(cmd("sketch.ellipse", center=list(c.c), major=P(0), minor_radius=c.q, axes=False))
        elif c.kind == "conic": out.append(cmd("sketch.conic", start=list(c.P), end=list(c.Q), apex=list(c.A), rho=c.rho))
        else: out.append(cmd("sketch.spline.control_point", points=[list(p) for p in (c.P[:-c.d] if c.closed else c.P)], degree=c.d, periodic=c.closed))
    return out


def sketch(F, curves, z=0): return [cmd("sketch.create", name="K", plane=dict(origin=F.p([0, 0, z]), x_dir=F.d([1, 0, 0]), y_dir=F.d([0, 1, 0])))]+draw(curves)+[cmd("sketch.finish")]


def poly(*pts): return [Line(a, b) for a, b in zip(pts, pts[1:]+pts[:1])]


def loops_moved(O, holes, names, by):
    """Edges of an outline and of its holes by name; a positive distance moves a hole's edge into the hole."""
    return holed(O, holes, {k: by[x] for k, x in enumerate(names[0]) if by.get(x)}, [{k: -by[x] for k, x in enumerate(n) if by.get(x)} for n in names[1:]])


def flat(name, make):
    def build(S, r, F):
        O = make(S, r); holes = []
        if isinstance(O, tuple): O, holes = O[0], [h if isinstance(h, list) else [h] for h in O[1:]]
        names = [[f"{c.kind}{i}" for i, c in enumerate(O)]]+[[f"hole{n} {c.kind}{i}" for i, c in enumerate(h)] for n, h in enumerate(holes)]
        E = {k: Edge(("hole's " if n else "")+c.kind, lambda f, c=c: F.p([*c.p(c.a+f*(c.b-c.a)), 0]), c.length()) for n, (L, N) in enumerate(zip([O]+holes, names)) for c, k in zip(L, N)}
        c = sketch(F, O+[x for h in holes for x in h])+[cmd("surface.patch", sketch="K", body_name="S", **({"profiles": [0]} if holes else {}))]
        for n, (L, N) in enumerate(zip([O]+holes, names)):
            for c_, k in zip(L, N): E[k].out = lambda f, c=c_, g=-1 if n else 1: (lambda v: F.d(unit([g*v[1], -g*v[0], 0])))(c.pdd(c.a+f*(c.b-c.a))[1])
        def inner(k, d, straight=False):            # a point of the sheet; no ends by hand
            c0 = next(c for c, n in zip(O, names[0]) if n == k) if k in names[0] else None
            if c0 is None: return None, "a hole's edge"
            p, (u, v), _ = c0.pdd(c0.a+.5*(c0.b-c0.a)); q = math.hypot(u, v); e = 1e-3*size_of; return F.p([p[0]-e*v/q, p[1]+e*u/q, 0]), "both ways alike"
        size_of = S
        out = Sheet(name, "plane", c, area_of(O)-sum(map(area_of, holes)), E, lambda by: loops_moved(O, holes, names, by)); out._inner = inner; out.loops = names; return out
    return build


def rounded(S, r):
    w, h = S*r(.6, 1), S*r(.3, .6); q = S*r(.05, .12); out = []
    for (x, y), a in zip([(w-q, q), (w-q, h-q), (q, h-q), (q, q)], (-1, 0, 1, 2)): out.append(Arc((x, y), q, a*math.pi/2, (a+1)*math.pi/2))
    full = []
    for a, b in zip(out[-1:]+out[:-1], out): full += [Line(a.p(1), b.p(0)), b]
    return full


def with_side(make):
    """A rectangle whose right side is another curve from its lower to its upper corner."""
    def f(S, r):
        w, h = S*r(.6, 1), S*r(.4, .8); return [Line((0, 0), (w, 0)), make(w, h, S, r), Line((w, h), (0, h)), Line((0, h), (0, 0))]
    return f


def bulge(w, h, S, r, sign=1):
    R = h*r(.55, 1.5); m = math.asin(h/2/R); x = w-sign*R*math.cos(m)
    return Arc((x, h/2), R, -m, m) if sign > 0 else Arc((x, h/2), R, math.pi+m, math.pi-m)


def slot(S, r): w, q = S*r(.5, .8), S*r(.1, .2); return [Line((0, -q), (w, -q)), Arc((w, 0), q, -math.pi/2, math.pi/2), Line((w, q), (0, q)), Arc((0, 0), q, math.pi/2, 1.5*math.pi)]


FLAT = dict(
    rectangle=lambda S, r: poly((0, 0), (S*r(.6, 1), 0)) and (lambda w, h: poly((0, 0), (w, 0), (w, h), (0, h)))(S*r(.6, 1), S*r(.3, .9)),
    leaning=lambda S, r: poly((0, 0), (S*r(.6, 1), S*r(-.1, .1)), (S*r(.5, 1.1), S*r(.4, .7)), (S*r(-.15, .15), S*r(.4, .7))),
    triangle=lambda S, r: poly((0, 0), (S*r(.6, 1), 0), (S*r(.1, .8), S*r(.5, .9))),
    L=lambda S, r: (lambda w, h, a, b: poly((0, 0), (w, 0), (w, b), (a, b), (a, h), (0, h)))(S*r(.7, 1), S*r(.7, 1), S*r(.2, .4), S*r(.2, .4)),
    circle=lambda S, r: [Arc((0, 0), S*r(.3, .5), 0, TAU)],
    ellipse=lambda S, r: (lambda a: [Arc((0, 0), a, 0, TAU, a*r(.35, .9), r(0, 3))])(S*r(.3, .5)),
    closed_spline=lambda S, r: [Spline([(S*k*math.cos(a), S*k*math.sin(a)) for a, k in ((TAU*i/7, r(.35, .5)) for i in range(7))], 3, True)],
    slot=slot, rounded_rectangle=rounded,
    arc_side=with_side(bulge), hollow_arc_side=with_side(lambda *a: bulge(*a, sign=-1)),
    conic_side=with_side(lambda w, h, S, r: Conic((w, 0), (w+S*r(.1, .3), h*r(.3, .7)), (w, h), r(.3, .7))),
    spline_side=with_side(lambda w, h, S, r: Spline([(w, 0), (w+S*r(.02, .12), h*.2), (w+S*r(-.08, .08), h*.45), (w+S*r(-.05, .1), h*.7), (w, h)])),
    with_hole=lambda S, r: (poly((0, 0), (S, 0), (S, S*.7), (0, S*.7)), Arc((S*.5, S*.35), S*r(.1, .2), 0, TAU)))


def moved_by(curves, dx, dy):
    for c in curves:
        if c.kind == "line": c.P, c.Q = (c.P[0]+dx, c.P[1]+dy), (c.Q[0]+dx, c.Q[1]+dy)
        elif c.kind in ("spline", "closed spline"): c.P = [(x+dx, y+dy) for x, y in c.P]
        else: c.c = (c.c[0]+dx, c.c[1]+dy)
    return curves


def halfdisc(S, r): q = S*r(.12, .2); return [Line((-q, 0), (q, 0)), Arc((0, 0), q, 0, math.pi)]


HOLE = dict(
    two_arcs=lambda S, r: (lambda q: [Arc((0, 0), q, 0, math.pi), Arc((0, 0), q, math.pi, TAU)])(S*r(.1, .2)),
    square=lambda S, r: (lambda w, h: poly((-w, -h), (w, -h), (w, h), (-w, h)))(S*r(.1, .25), S*r(.08, .2)),
    triangle=lambda S, r: poly((-S*r(.1, .2), -S*r(.05, .15)), (S*r(.1, .2), -S*r(.05, .15)), (S*r(-.1, .1), S*r(.08, .2))),
    L=lambda S, r: (lambda w, a: poly((-w, -w), (w, -w), (w, a-w), (a-w, a-w), (a-w, w), (-w, w)))(S*r(.12, .2), S*r(.08, .15)),
    slot=lambda S, r: slot(S*.35, r), halfdisc=halfdisc, rounded=lambda S, r: rounded(S*.4, r),
    ellipse=lambda S, r: (lambda a: [Arc((0, 0), a, 0, TAU, a*r(.35, .9), r(0, 3))])(S*r(.1, .2)),
    spline=lambda S, r: FLAT["closed_spline"](S*.4, r))


def pierced(names):
    """A rectangle with these holes side by side, not in its middle."""
    def f(S, r):
        O = poly((0, 0), (S, 0), (S, S*.7), (0, S*.7)); H = []
        for i, n in enumerate(names):
            c = HOLE[n](S*(1 if len(names) == 1 else .7), r); P = [x.p(x.a+(x.b-x.a)*k/20) for x in c for k in range(21)]; x0, x1, y0, y1 = min(p[0] for p in P), max(p[0] for p in P), min(p[1] for p in P), max(p[1] for p in P)
            H.append(moved_by(c, S*((i+.5)/len(names)+r(-.05, .05))-(x0+x1)/2, S*(.35+r(-.05, .05))-(y0+y1)/2))
        return (O, *H)
    return f


FLAT.update({"hole_"+k: pierced([k]) for k in HOLE}, holes_square_L=pierced(["square", "L"]), holes_two_arcs_slot=pierced(["two_arcs", "slot"]))


def wall(name, make):
    """A curve extruded: its rims and, when it is open, its two sides."""
    def build(S, r, F):
        c = make(S, r); h = S*r(.3, 1); L = c.length(); a, b = c.a, c.b
        E = {"top": Edge(c.kind, lambda f: F.p([*c.p(a+f*(b-a)), h]), L), "foot": Edge(c.kind, lambda f: F.p([*c.p(a+f*(b-a)), 0]), L)}
        if not c.closed: E["start"], E["end"] = Edge("side", lambda f: F.p([*c.p(a), f*h]), h), Edge("side", lambda f: F.p([*c.p(b), f*h]), h)
        def move(by):
            if any(k in by and by[k] > 0 and not c.goes_on for k in ("start", "end")) and len(by) > 1: return None, "two at a spline's corner"
            l, k = L+by.get("start", 0)+by.get("end", 0), h+by.get("top", 0)+by.get("foot", 0)
            if l <= 0 or k <= 0: return None, "used up"
            if c.kind == "arc" and l >= 2*math.pi*c.r*.999: return None, "a full turn"
            if c.kind == "spline" and any(by.get(x, 0) > 0 for x in ("start", "end")): return None, "a spline continued"
            return l*k, None
        E["top"].out, E["foot"].out = lambda f: F.d([0, 0, 1]), lambda f: F.d([0, 0, -1])
        if not c.closed: E["start"].out, E["end"].out = lambda f: F.d(unit([-x for x in c.pdd(a)[1]]+[0])), lambda f: F.d(unit([*c.pdd(b)[1], 0]))
        out = Sheet(name, "extruded "+c.kind, sketch(F, [c])+[cmd("surface.extrude", sketch="K", curves=ids([c]), distance=h, body_name="S")], L*h, E, move)
        def inner(k, d, straight=False):
            P = lambda t, z: F.p([*c.p(t), z])
            if k in ("top", "foot"):
                if d >= .98*h: return None, "no room"
                z = d if k == "foot" else h-d; return P(a+.4*(b-a), z/2 if k == "foot" else h-d/2), None if c.closed else [P(a, z), P(b, z)]
            if d >= .98*L: return None, "no room"
            if c.kind == "arc":
                x = 2*c.r*math.asin(d/2/c.r) if straight and d < 2*c.r else d
                if straight and d >= 1.98*c.r or x >= .98*L: return None, "no room"
                t = x/L if k == "start" else 1-x/L
            else:                                                       # the first place that far along the curve, or that far away
                p0 = c.p(a if k == "start" else b); w = (b-a)*(1 if k == "start" else -1); z = a if k == "start" else b
                far = (lambda t: math.dist(p0, c.p(z+t*w))-d) if straight else lambda t: abs(c.length(z, z+t*w) if w > 0 else c.length(z+t*w, z))-d
                i = next((i for i in range(1, 201) if far(i/200) > 0), None)
                if i is None or i > 196: return None, "no room"
                lo, hi = (i-1)/200, i/200
                for _ in range(60): m = (lo+hi)/2; lo, hi = (lo, m) if far(m) > 0 else (m, hi)
                t = z+lo*w
            return P((t+(a if k == "start" else b))/2, .4*h), [P(t, 0), P(t, h)]
        out._inner = inner; out.F0, out.axis = F.p([0, 0, 0]), F.d([0, 0, 1]); out.of = dict(base="extruded", c=c, h=h, L=L); return out
    return build


WALL = dict(
    arc_wall=lambda S, r: Arc((0, 0), S*r(.3, .6), 0, r(1, 5)), tube=lambda S, r: Arc((0, 0), S*r(.2, .5), 0, TAU),
    ellipse_tube=lambda S, r: (lambda a: Arc((0, 0), a, 0, TAU, a*r(.35, .9)))(S*r(.3, .5)),
    conic_wall=lambda S, r: Conic((0, 0), (S*r(.3, .7), S*r(.3, .8)), (S, 0), r(.3, .7)),
    spline_wall=lambda S, r: Spline([(0, 0), (S*.2, S*r(0, .3)), (S*.45, S*r(-.2, .2)), (S*.7, S*r(0, .3)), (S, 0)]))


def pierced_wall(name, full, shape):
    """A cylinder with a hole cut through one side of it by an extruded outline; worked out unrolled."""
    def build(S, r, F):
        R = S*r(.3, .5); w = TAU if full else r(2.6, 4.5); h = S*r(.6, 1); a = S*r(.08, .15); b = a*r(.6, 1.2); m = w/2 if not full else r(1, 5); z = h*r(.4, .6); W = R*w
        if shape == "round":
            def f(t): q, q1, q2 = a*math.cos(t)/R, -a*math.sin(t)/R, -a*math.cos(t)/R; k = 1-q*q; return (R*(m+math.asin(q)), z+a*math.sin(t)), (R*q1/math.sqrt(k), a*math.cos(t)), (R*(q2/math.sqrt(k)+q*q1*q1/k**1.5), -a*math.sin(t))
            H = [Param(f, 0, TAU)]; H[0].kind = "round hole"; T = [Arc((0, 0), a, 0, TAU)]
        else:
            u, v = R*math.asin(a/R), b; x = lambda s: R*m+s*u; H = poly((x(-1), z-v), (x(1), z-v), (x(1), z+v), (x(-1), z+v)); T = poly((-a, -v), (a, -v), (a, v), (-a, v))
        # the tool's sketch: x along the tangent at m, y up the axis, looking at the wall from outside
        ex, ey, ez = [-math.sin(m), math.cos(m), 0], [0, 0, 1], [math.cos(m), math.sin(m), 0]; at = lambda p, d: [R*d*ez[i]+p[0]*ex[i]+(p[1]+z)*ey[i] for i in range(3)]
        c = sketch(F, [Arc((0, 0), R, 0, w)])+[cmd("surface.extrude", sketch="K", curves=["c1" if full else "a1"], distance=h, body_name="S"),
             cmd("sketch.create", name="H", plane=dict(origin=F.p(at((0, 0), .3)), x_dir=F.d(ex), y_dir=F.d(ey)))]+draw(T)+[cmd("sketch.finish"), cmd("surface.extrude", sketch="H", curves=ids(T), distance=R*1.2, body_name="Tool"),
             cmd("surface.trim", body="S", tool=dict(body="Tool"), keep=F.p([R*math.cos(m+.6*(1 if full else 1)), R*math.sin(m+.6), .02*h]))]
        O = poly((0, 0), (W, 0), (W, h), (0, h)); names = [["foot", "end", "top", "start"], [f"hole {i}" for i in range(len(H))]]
        L = lambda u, v: F.p([R*math.cos(u/R), R*math.sin(u/R), v]); E = {}
        for loop, N in ((O, names[0]), (H, names[1])):
            for x, k in zip(loop, N):
                if full and k in ("start", "end"): continue
                E[k] = Edge(("circle" if full else "arc") if k in ("foot", "top") else "side" if k in ("start", "end") else "hole's "+("round" if x.kind != "line" else "ruling" if abs(x.P[0]-x.Q[0]) < 1e-12 else "arc"), lambda f, x=x: L(*x.p(x.a+f*(x.b-x.a))), x.length())
        def move(by):
            if not full and W+by.get("start", 0)+by.get("end", 0) > TAU*R*.98: return None, "a full turn"
            return loops_moved(O, [H], names, by)
        out = Sheet(name, "extruded arc", c, W*h-area_of(H), E, move); out.loops = [["foot"], ["top"], names[1]] if full else names; return out
    return build


def turned(name, full):
    """Cones, balls and rings: a line or arc turned about the local Y axis, through `w`; rims at both ends and, short of a full turn, two sides."""
    def build(S, r, F):
        w = TAU if full else r(1, 5); base = name.split("_")[0]
        if base == "cone":
            r0, r1, h = S*r(.4, .6), S*r(.1, .35), S*r(.3, .9); c = Line((r0, 0), (r1, h)); l = math.hypot(h, r0-r1); s = (r0-r1)/l
            band = lambda lo, hi: w*(r0*(hi-lo)-s*(hi*hi-lo*lo)/2); top, foot, reach = (0, l), None, r0/s-l
            rad = lambda q: r0-s*q
            along = lambda d, lo, hi: integral(lambda q: (lambda p: p*math.asin(d/p) if abs(d) < p else math.nan)(r0/s-q), lo, hi)
            side = lambda d, lo, hi: d*(hi-lo)          # unrolled: Extend carries the rims on straight (along geodesics), square to the side line
        elif base == "ball":
            R, a, b = S*r(.3, .6), r(-1.1, -.1), r(.2, 1.1); c = Arc((0, 0), R, a, b); l = R*(b-a); rad = lambda q: R*math.cos(a+q/R)
            band = lambda lo, hi: w*R*R*(math.sin(a+hi/R)-math.sin(a+lo/R))
            along = lambda d, lo, hi: integral(lambda q: (lambda k: rad(q)*math.asin(math.sin(d/R)/k) if abs(math.sin(d/R)) < k else math.nan)(rad(q)/R), lo, hi)
            side = lambda d, lo, hi: R*math.sin(d/R)*(hi-lo)   # the band beside a great circle, its ends along great circles square to it
        else:
            R, q0, a, b = S*r(.4, .6), S*r(.1, .2), r(-1.2, 0), r(.5, 2); c = Arc((R, 0), q0, a, b); l = q0*(b-a); rad = lambda q: R+q0*math.cos(a+q/q0)
            band = lambda lo, hi: w*(R*(hi-lo)+q0*q0*(math.sin(a+hi/q0)-math.sin(a+lo/q0))); side = along = None
        L3 = lambda x, y, t: F.p([x*math.cos(t), y, x*math.sin(t)]); p, q = c.p(0), c.p(1)
        E = {"low": Edge("circle" if full else "arc", lambda f: L3(*p, f*w), p[0]*w), "high": Edge("circle" if full else "arc", lambda f: L3(*q, f*w), q[0]*w)}
        if not full: E["start"], E["end"] = Edge("side", lambda f: L3(*c.p(f), 0), l), Edge("side", lambda f: L3(*c.p(f), w), l)
        def move(by):
            lo, hi = -by.get("low", 0), l+by.get("high", 0); d = [by[k] for k in ("start", "end") if k in by]
            if lo >= hi: return None, "used up"
            if min(rad(lo+(hi-lo)*i/50) for i in range(51)) <= 0.02*S: return None, "past the apex or a pole"
            if base == "ball" and hi-lo > 3*R or base == "ring" and hi-lo > 6*q0: return None, "all the way round"
            out = band(lo, hi)
            if d and len(by) > len(d): return None, "a side and a rim"
            for x in d:
                if side is None: return None, "no closed form"
                out += (along if outline.ALONG or x < 0 else side)(x, lo, hi)          # pulled back, the rims stay the circles they were
            m = min(rad(lo), rad(hi))
            if out != out or sum(abs(x) for x in d) > .5*m or m*w+sum(d) <= 0 or d and m*(TAU-w) <= 1.3*sum(d): return None, "too near a full turn or the axis"
            return out, None
        def inner(k, d, straight=False):
            at = lambda f, t: L3(*c.p(f), t)
            if k in ("low", "high"):
                if straight and base != "cone": q_ = 2*(R if base == "ball" else q0); d = q_*math.asin(d/q_) if d < q_ else 9*l
                if d >= .98*l: return None, "no room"
                f = d/l if k == "low" else 1-d/l; return at(f/2 if k == "low" else (1+f)/2, .4*w), None if full else [at(f, 0), at(f, w)]
            if base == "ring": return None, "no closed form"
            # Offset Curve goes square from each point of its source and no further: the ends lie square to the side's ends, or where that leaves the face
            z = (lambda x: x) if k == "start" else (lambda x: w-x)
            if base == "cone" and straight:       # in the plane square to the side at t along it, d from it: slant q = hypot(t, d), and the angle between the two rulings has cosine t/q
                P0, P1 = r0/s, r0/s-l; turn = lambda t: (t/math.hypot(t, d)-1+s*s)/(s*s)
                if d >= .98*P0 or math.hypot(P1, d) >= .98*P0 or turn(P1) <= -.98: return None, "no room"
                x0, x1 = math.acos(turn(math.sqrt(P0*P0-d*d))), math.acos(turn(P1))
                if max(x0, x1) >= .98*w: return None, "no room"
                return at(.5, z(min(x0, x1)/2)), [at(0, z(x0)), at((P0-math.hypot(P1, d))/l, z(x1))]
            if base == "cone":
                P0, P1 = r0/s, r0/s-l; u1, x0, x1 = math.hypot(P1, d), math.asin(min(1, d/P0))/s, math.atan2(d, P1)/s
                if d >= .98*P0 or u1 >= .98*P0 or max(x0, x1) >= .98*w: return None, "no room"
                f = (P0-u1)/l; return at(.5, z(math.asin(d/(P0+P1)*2)/s/2) if d < (P0+P1)/2 else z(x0/2)), [at(0, z(x0)), at(f, z(x1))]
            if straight and d > 1.9*R: return None, "no room"
            e = 2*math.asin(d/2/R) if straight else d/R; end = lambda v: (math.atan2(math.sin(e), math.cos(v)*math.cos(e)), R*math.sin(v)*math.cos(e))
            if e > 1.4 or a > 0 or b < 0: return None, "no room"
            (x0, y0), (x1, y1) = end(a), end(b)
            if max(x0, x1) >= .98*w: return None, "no room"
            return at(-a/(b-a), z(e/2)), [L3(math.sqrt(R*R-y*y), y, z(x)) for x, y in ((x0, y0), (x1, y1))]
        D3 = lambda x, y, t: F.d(unit([x*math.cos(t), y, x*math.sin(t)]))
        E["low"].out, E["high"].out = lambda f: D3(*[-x for x in c.pdd(0)[1]], f*w), lambda f: D3(*c.pdd(1)[1], f*w)
        if not full: E["start"].out, E["end"].out = lambda f: F.d([0, 0, -1]), lambda f: F.d([-math.sin(w), 0, math.cos(w)])
        out = Sheet(name, base, sketch(F, [c])+[cmd("surface.revolve", sketch="K", curves=ids([c]), axis=dict(origin=F.p([0, 0, 0]), dir=F.d([0, 1, 0])), angle=f"{math.degrees(w):.12g} deg", body_name="S")], band(0, l), E, move); out._inner = inner
        out.F0, out.axis = F.p([0, 0, 0]), F.d([0, 1, 0])
        out.of = dict(base=base, w=w, l=l, L3=L3, c=c, rad=rad, side=side, **(dict(slant=r0/s, sin=s) if base == "cone" else dict(R=R, a=a, b=b, q=None if base == "ball" else q0))); return out
    return build


PIERCED = {f"{b}_{k}_hole": pierced_wall(f"{b}_{k}_hole", b == "tube", k) for b in ("tube", "arc") for k in ("round", "window")}
KINDS = {**{k: flat(k, f) for k, f in FLAT.items()}, **PIERCED, **{k: wall(k, f) for k, f in WALL.items()},
         **{b+x: turned(b+x, x == "_full") for b in ("cone", "ball", "ring") for x in ("", "_full")}}

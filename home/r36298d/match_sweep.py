#!/usr/bin/env python3
"""Surface Match on sheets of several faces (#36287), against values worked out without the kernel.

  match_sweep.py run CLI [--old CLI] [--n 600] [--seed 1] [--jobs 3] [--minutes 20] [--only FAMILY,..] [--out DIR] [--show]
  match_sweep.py values OLD [--n 200]        checks the hand values with a release, which rebuilds the face alone: the sheet as drawn, the rebuilt face's area and rim
  match_sweep.py joined OLD [--n 200]        the same faces with a release in two steps, matched alone and then stitched: checks what is said here to be joined
  match_sweep.py save OLD --n 60 --out DIR   designs saved by a release;  match_sweep.py open DIR CLI: opened, the target moved by its parameter, values by hand
  match_sweep.py report DIR

A face is matched to a target that carries its own surface on (so the rebuilt face is known: a longer or shorter rectangle, cylinder, cone), at a share d of
its size further out (+) or in (-). Its neighbours stand on any of its edges, on part of one, past its end, on a hole's rim. By hand:
- faces: as many as before, each kept one with its area and its name; the rebuilt one with the area of the longer or shorter face;
- joined or not: the edges' total length. A joined edge counts once, one that came apart twice. Straight outlines are split where another face's corner lies on them,
  so for flat sheets the number of edges is known too;
- what is said: how many neighbours lost a part of their shared edge, and whether the rebuilt face runs into another one.
Where the rebuilt face has no closed form (a tilted or a wider target, balls, rings) its area and rim are those of the same match on that face alone.
"""
import argparse, collections, concurrent.futures, json, math, os, random, re, sys, tempfile, time
sys.dont_write_bytecode = True
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
import sweep, sheets, verify, vary
from sheets import Frame, cmd, draw, ids, unit
from outline import Arc, Line, area as area_of
TAU = math.tau; M = cmd("inspect.measure"); LOOK = [cmd("model.faces", body="S"), cmd("model.edges", body="S")]
BAD = ("hangs or crashes", "refused", "a face is lost", "a kept face changed", "the rebuilt face is another", "apart, no message", "apart, though it runs along", "joined, though it does not run along", "its seam stays open",
       "not said that it came apart", "said to be apart, it is not", "another number of faces said", "crossing not said", "said to cross, it does not", "could not be checked", "names changed", "another number of edges",
       "next: match again", "next: offset a kept face", "next: thicken", "saved: changes, no message", "saved: does not follow", "slow")


def add(p, *vs):
    p = list(p)
    for k, v in vs: p = [a+k*b for a, b in zip(p, v)]
    return p


class Face:
    """A face's outline: straight edges as pairs of points, curved ones as (name, length), and its area."""
    def __init__(s, area, straight=(), curved=()): s.area, s.straight, s.curved = area, [tuple(map(tuple, e)) for e in straight], list(curved)
    def corners(s): return [p for e in s.straight for p in e]


def rim(*pts): return [(a, b) for a, b in zip(pts, pts[1:]+pts[:1])]


def split(edges, corners, eps):
    out = []
    for a, b in edges:
        l = math.dist(a, b); v = [(y-x)/l for x, y in zip(a, b)]; T = [0, l]
        for p in corners:
            t = sum((x-y)*z for x, y, z in zip(p, a, v))
            if eps < t < l-eps and math.dist(p, add(a, (t, v))) < eps: T.append(t)
        T.sort(); T = [t for i, t in enumerate(T) if not i or t-T[i-1] > eps]; out += [(tuple(add(a, (x, v))), tuple(add(a, (y, v)))) for x, y in zip(T, T[1:])]
    return out


def sewn(faces, eps, before=()):
    """(number of straight edges, the edges' total length, [length each face shares with the first one]) with every edge split at the corners of the others and of `before`."""
    C = [p for f in faces for p in f.corners()]+[p for f in before for p in f.corners()]; key = lambda e: tuple(sorted(tuple(round(x/eps/4) for x in p) for p in e)); seen = {}; own = []
    # the corners `before` had split the kept faces, not the rebuilt one, unless they are corners of a kept face now
    now = [p for f in faces for p in f.corners()]; kept = [split(f.straight, C, eps) for f in faces[1:]]; first = split(faces[0].straight, now+[p for k in kept for e in k for p in e], eps) if faces else []
    for es, f in zip([first]+kept, faces):
        mine = {key(e): math.dist(*e) for e in es}; mine.update({("curve", n): l for n, l in f.curved}); own.append(mine); seen.update(mine)
    return sum(k[0] != "curve" for k in seen), sum(seen.values()), [sum(l for k, l in o.items() if k in own[0]) for o in own]


def patch(F, body, o, x, y, loops, **more): return [cmd("sketch.create", name=body+" sketch", plane=dict(origin=F.p(o), x_dir=F.d(x), y_dir=F.d(y)))]+draw(loops)+[cmd("sketch.finish"), cmd("surface.patch", sketch=body+" sketch", body_name=body, **more)]


def quad(F, body, p, x, y, a, b): return patch(F, body, p, x, y, sheets.poly((0, 0), (a, 0), (a, b), (0, b)))


def pulled(F, body, o, x, y, curves, by): return [cmd("sketch.create", name=body+" sketch", plane=dict(origin=F.p(o), x_dir=F.d(x), y_dir=F.d(y)))]+draw(curves)+[cmd("sketch.finish"), cmd("surface.extrude", sketch=body+" sketch", curves=ids(curves), distance=by if isinstance(by, str) else round(by, 12), body_name=body)]


def spun(F, body, c, w): return [cmd("sketch.create", name=body+" sketch", plane=dict(origin=F.p([0, 0, 0]), x_dir=F.d([1, 0, 0]), y_dir=F.d([0, 1, 0])))]+draw([c])+[cmd("sketch.finish"), cmd("surface.revolve", sketch=body+" sketch", curves=ids([c]), axis=dict(origin=F.p([0, 0, 0]), dir=F.d([0, 1, 0])), angle=f"{math.degrees(w):.12g} deg", body_name=body)]


def stitched(bodies): return [cmd("surface.stitch", bodies=bodies, allow_open=True)] if len(bodies) > 1 else []
def matched(at, target_at, order, body="S", target="Tg"): return [cmd("surface.match", body=body, target=target, edges=target_at, order=order, **({"faces": at} if at else {}))]


def shares(rng, room): return rng.choice([1, 1, -1])*rng.choice([.0005, .02, .1, .2, .4, .8])*room


def flat(rng, S, F):
    """A rectangle w x h in z = 0, its edge x = w matched to x = w + d, with rectangles standing on any of its edges at 90 to 180 degrees."""
    r = rng.uniform; w, h = S*r(.5, 1), S*r(.4, 1); d = shares(rng, .5*min(w, h)); target = rng.choice(["in its plane"]*6+["tilted", "wider"]); pick = rng.choice(["middle", "a quarter in", "near a corner", "beside the kept edge", "two"])
    if rng.random() < .06: d = 0.0
    where = [e for e in ("kept", "side 0", "side h", "matched") if rng.random() < (.55 if e != "matched" else .3)] or [rng.choice(["kept", "side 0", "matched"])]
    if target != "in its plane": where = [e for e in where if e != "matched"] or ["kept"]; d = abs(d) or .1*w
    base, N, G = quad(F, "S", (0, 0, 0), (1, 0, 0), (0, 1, 0), w, h), [], []; names = ["S"]; leans, runs = [], []
    for e in where:
        o, u, out, l = {"kept": ((0, 0, 0), (0, 1, 0), (-1, 0, 0), h), "matched": ((w, 0, 0), (0, 1, 0), (1, 0, 0), h), "side 0": ((0, 0, 0), (1, 0, 0), (0, -1, 0), w), "side h": ((0, h, 0), (1, 0, 0), (0, 1, 0), w)}[e]
        a, b = 0, l; run = rng.choice(["whole", "whole", "part", "past the end"])
        if run == "part": a, b = l*r(.1, .35), l*r(.6, .95)
        if run == "past the end" and (not e.startswith("side") or "matched" in where): run = "whole"
        if run == "past the end": b = l+rng.choice([.05, .3, .7])*w
        t = math.radians(rng.choice([90, 90, 90, 120, 150, 180])); g = S*r(.15, .5); v = [-math.cos(t)*x+math.sin(t)*z for x, z in zip(out, (0, 0, 1))]
        p, q = add(o, (a, u)), add(o, (b, u)); body = f"N{len(N)}"; base += quad(F, body, p, u, v, b-a, g); names.append(body); leans.append(round(math.degrees(t))); runs.append(run)
        N.append(Face((b-a)*g, rim(p, q, add(q, (g, v)), add(p, (g, v))))); G.append((add(p, ((b-a)/2, u), (g/2, v)), t))
    # the rectangles on two coplanar or leaning sides never cover each other: they only leave outwards
    floor = lambda x: Face(x*h, rim((0, 0, 0), (x, 0, 0), (x, h, 0), (0, h, 0))); T = max(d, 0)+.6*w; y0 = h*r(.1, .6)
    P = {"middle": [(.5*w, .5*h)], "a quarter in": [(.25*w, .3*h)], "near a corner": [(.995*w, .006*h)], "beside the kept edge": [(.002*w, .5*h)], "two": [(.2*w, .7*h), (.8*w, .4*h)]}[pick]; at = [F.p([*p, 0]) for p in P]
    if target == "in its plane": tg = lambda D, name="Tg": pulled(F, name, (w+T, 0, 0), (0, 1, 0), (0, 0, 1), [Line((0, 0), (h, 0))], D)
    elif target == "tilted": b = r(.2, 1.2); tg = lambda D, name="Tg": quad(F, name, (w+d, 0, 0), (math.cos(b), 0, -math.sin(b)), (0, 1, 0), .5*w, h)
    else: k = h*r(.05, .3); tg = lambda D, name="Tg": quad(F, name, (w+d, -k, 0), (1, 0, 0), (0, 1, 0), .5*w, h+2*k)
    f = rng.choice([.5, .25, .04]); y = f*h
    out = dict(base=base, names=names, first=floor(w), rebuilt=floor if target == "in its plane" else None, place=w, kept=N, target=tg, pull=lambda e: f"D - {T:.12g} mm" if e is None else e-T, at=at, near=lambda e: [F.p([w+e, y, 0])], d=d, T=T,
               axes=dict(target=target, neighbours=len(N), on="+".join(where), lean=max(leans), runs="+".join(sorted(set(runs))), pick=pick), polygons=True, next_offset=(F.p(G[0][0]), N[0].area), spot=[])
    if "matched" in where and 180 in [l for l, e in zip(leans, where) if e == "matched"] and d > 0: out["crosses"] = None       # laid over a coplanar neighbour: any message will do
    if target != "in its plane": out["leaves"] = [k for k, e in enumerate(where) if e.startswith("side")]
    return out


def hole(rng, S, F):
    """The rectangle with a hole of any shape, a tube on its rim or a plug in it."""
    r = rng.uniform; w, h = S, S*r(.7, 1); name = rng.choice(list(sheets.HOLE)+["circle"]); H = [Arc((0, 0), S*r(.08, .18), 0, TAU)] if name == "circle" else sheets.HOLE[name](S, r); H = H if isinstance(H, list) else [H]
    P = [c.p(c.a+(c.b-c.a)*k/20) for c in H for k in range(21)]; mid = [(min(p[i] for p in P)+max(p[i] for p in P))/2 for i in (0, 1)]; H = sheets.moved_by(H, .4*w-mid[0], .5*h-mid[1]); x1 = max(p[0] for p in P)-mid[0]+.4*w
    A, L = area_of(H), sum(c.length() for c in H); how = rng.choice(["tube", "tube", "plug"]); g = S*r(.1, .5); d = shares(rng, .3*S); d = max(d, x1+.06*S-w)
    base = patch(F, "S", (0, 0, 0), (1, 0, 0), (0, 1, 0), sheets.poly((0, 0), (w, 0), (w, h), (0, h))+H, profiles=[0]); base += pulled(F, "N0", (0, 0, 0), (1, 0, 0), (0, 1, 0), H, g) if how == "tube" else patch(F, "N0", (0, 0, 0), (1, 0, 0), (0, 1, 0), H)
    floor = lambda x: Face(x*h-A, rim((0, 0, 0), (x, 0, 0), (x, h, 0), (0, h, 0)), [("rim", L)]); T = max(d, 0)+.6*w; wall = rng.random() < .4; names = ["S", "N0"]; N = [Face(L*g if how == "tube" else A, (), [("rim", L)]+([("top", L)] if how == "tube" else []))]
    if wall: base += quad(F, "N1", (0, 0, 0), (0, 1, 0), (0, 0, 1), h, g); names.append("N1"); N.append(Face(h*g, rim((0, 0, 0), (0, h, 0), (0, h, g), (0, 0, g))))
    return dict(base=base, names=names, tol=3e-6, first=floor(w), rebuilt=floor, place=w, kept=N, at=[F.p([.97*w, .05*h, 0])], near=lambda e: [F.p([w+e, .4*h, 0])], d=d, T=T, pull=lambda e: f"D - {T:.12g} mm" if e is None else e-T,
                target=lambda D, name="Tg": pulled(F, name, (w+T, 0, 0), (0, 1, 0), (0, 0, 1), [Line((0, 0), (h, 0))], D), axes=dict(target="in its plane", hole=name, neighbours=len(N), on="hole: "+how+(" + kept" if wall else "")), several=True)


def hook(rng, S, F):
    """The rectangle, a wall on its kept edge, a roof over it and a last face hanging from the roof at x = w + q down to z = low: the rebuilt face passes it, reaches it or runs into it."""
    r = rng.uniform; w, h, H = S*r(.4, .8), S*r(.4, 1), S*r(.2, .6); q = rng.choice([.1, .3])*S; low = rng.choice([-.3, 0, 0, .3, .02])*H; how = rng.choice(["short of it", "to it", "past it"]); d = q*{"short of it": rng.choice([.3, .9]), "to it": 1, "past it": rng.choice([1.1, 1.8])}[how]; X = w+q
    y = (0, 1, 0); base = quad(F, "S", (0, 0, 0), (1, 0, 0), y, w, h)+quad(F, "N0", (0, 0, 0), y, (0, 0, 1), h, H)+quad(F, "N1", (0, 0, H), (1, 0, 0), y, X, h)+quad(F, "N2", (X, 0, low), y, (0, 0, 1), h, H-low)
    R = lambda *p: rim(*p); N = [Face(h*H, R((0, 0, 0), (0, h, 0), (0, h, H), (0, 0, H))), Face(X*h, R((0, 0, H), (X, 0, H), (X, h, H), (0, h, H))), Face(h*(H-low), R((X, 0, low), (X, h, low), (X, h, H), (X, 0, H)))]
    floor = lambda x: Face(x*h, rim((0, 0, 0), (x, 0, 0), (x, h, 0), (0, h, 0))); T = d+.5*w; meets = low <= 0 and d >= q*(1-1e-9) and not (low == 0 and how == "to it")
    return dict(base=base, names=["S", "N0", "N1", "N2"], first=floor(w), rebuilt=floor, place=w, kept=N, at=[F.p([.5*w, .5*h, 0])], near=lambda e: [F.p([w+e, .4*h, 0])], d=d, T=T, pull=lambda e: f"D - {T:.12g} mm" if e is None else e-T, polygons=True, crosses=meets, fixed=True,
                target=lambda D, name="Tg": pulled(F, name, (w+T, 0, 0), (0, 1, 0), (0, 0, 1), [Line((0, 0), (h, 0))], D), axes=dict(target="in its plane", neighbours=3, on="hook", runs=how, low="under it" if low < 0 else "level" if low == 0 else "over it"))


# Match leaves from the middle of the target's edge to the middle PARAMETER of the kept side: on a lopsided spline or conic that is aslant, and every release refuses it
# ("no face of the target holds the picked edges in the direction the match leaves in"). So those two are drawn symmetric here.
WALL = dict(sheets.WALL, conic_wall=lambda S, r: sheets.Conic((0, 0), (S*.5, S*r(.2, .7)), (S, 0), r(.3, .7)),
            spline_wall=lambda S, r: (lambda a, b: sheets.Spline([(0, 0), (S*.2, a), (S*.5, b), (S*.8, a), (S, 0)]))(S*r(0, .3), S*r(-.2, .3)))


def wall(rng, S, F):
    """A curve extruded, its top matched to a wall on the same curve; on its foot the same curve extruded down, or a floor, and strips on its sides.
    The rebuilt wall is a cubic through 33 stations: 0.74.0's area is within 3e-4 of L (h + d), on a flat ellipse within 5e-4 (measured with `values`)."""
    r = rng.uniform; kind = rng.choice(list(WALL)); c = WALL[kind](S, r); h = S*r(.3, 1); L = c.length(); d = shares(rng, .45*h); g = S*r(.15, .5); X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1); p, q = [*c.p(c.a), 0], [*c.p(c.b), 0]
    foot = rng.choice(["wall below", "wall below", "floor"]) if c.closed else rng.choice(["wall below", "wall below", "none"]); names = ["S"]; N = []; base = pulled(F, "S", (0, 0, 0), X, Y, [c], h); up = lambda a, z0, z1: (tuple([a[0], a[1], z0]), tuple([a[0], a[1], z1]))
    sides = lambda z0, z1: [up(p, z0, z1)]+([] if c.closed else [up(q, z0, z1)])
    if foot == "wall below": base += pulled(F, "N0", (0, 0, 0), X, Y, [c], -g); names.append("N0"); N.append(Face(L*g, sides(-g, 0), [("foot", L), ("low", L)]))
    elif foot == "floor": base += patch(F, "N0", (0, 0, 0), X, Y, [c]); names.append("N0"); N.append(Face(area_of([c]), (), [("foot", L)]))
    strips = [] if c.closed else [k for k in ("start", "end") if rng.random() < .4 or foot == "none" and k == "start"]
    for k in strips:
        a, t = (p, c.pdd(c.a)[1]) if k == "start" else (q, c.pdd(c.b)[1]); m = unit([t[1], -t[0]]) if rng.random() < .5 else [x*(-1 if k == "start" else 1) for x in unit(list(t))]; m = [*m, 0]; z = h*rng.choice([1, 1, .6]); body = f"N{len(N)}"
        base += quad(F, body, a, m, Z, g, z); names.append(body); N.append(Face(g*z, rim(tuple(a), tuple(add(a, (g, m))), tuple(add(a, (g, m), (z, Z))), tuple(add(a, (z, Z))))))
    face = lambda z: Face(L*z, sides(0, z), [("foot", L), ("top", L)]); T = max(d, 0)+.6*h; f = r(.1, .9); on = lambda z, f=f: F.p([*c.p(c.a+f*(c.b-c.a)), z])
    return dict(base=base, names=names, first=face(h), rebuilt=face, place=h, kept=N, at=[on(.6*h, r(.1, .9))], near=lambda e: [on(h+e)], d=d, T=T, seam=(lambda e: h+e) if c.closed else None, pull=lambda e: f"D - {T:.12g} mm" if e is None else e-T, tol=1e-3 if kind == "ellipse_tube" else 3e-4,
                target=lambda D, name="Tg": pulled(F, name, (0, 0, h+T), X, Y, [c], D), axes=dict(target="on its surface", curve=kind, neighbours=len(N), on="+".join(([foot] if foot != "none" else [])+strips)))


def turned(rng, S, F):
    """A cone, a ball's band or a ring's, its upper rim matched to the same surface carried on; on its lower rim a cylinder, a cone or a disc."""
    r = rng.uniform; kind = rng.choice(["cone", "cone", "ball", "ring"]); w = TAU if rng.random() < .5 else r(1, 5)
    if kind == "cone": r0, r1, hh = S*r(.4, .6), S*r(.15, .35), S*r(.3, .9); l = math.hypot(hh, r0-r1); pt = lambda s: (r0+(r1-r0)*s/l, hh*s/l); mk = lambda a, b: Line(pt(a), pt(b)); d = shares(rng, .4*l); d = min(d, l*.5*r1/(r0-r1)); T = max(d, 0)+min(.4*l, l*.3*r1/(r0-r1))
    else: R = S*r(.3, .6); q0, c0 = (R, 0) if kind == "ball" else (S*r(.1, .2), R); a = r(-1, -.3); l = q0*r(.7, 1.1); mk = lambda x, y: Arc((c0, 0), q0, a+x/q0, a+y/q0); pt = lambda s: (c0+q0*math.cos(a+s/q0), q0*math.sin(a+s/q0)); d = shares(rng, .3*l); T = max(d, 0)+.3*l
    band = lambda p, q: w*(p[0]+q[0])/2*math.dist(p, q); L3 = lambda x, y, t: (x*math.cos(t), y, x*math.sin(t)); o = pt(0); g = S*r(.15, .4); how = rng.choice(["cylinder", "cone"]+(["disc"] if w == TAU else [])); base = spun(F, "S", mk(0, l), w); lo = (o[0] if how == "cylinder" else o[0]*r(1.05, 1.4), o[1]-g)
    ends = lambda p, q: [(L3(*p, 0), L3(*q, 0))]+([] if w == TAU else [(L3(*p, w), L3(*q, w))])
    if how == "disc": base += patch(F, "N0", (0, o[1], 0), (1, 0, 0), (0, 0, 1), [Arc((0, 0), o[0], 0, TAU)]); N = [Face(math.pi*o[0]**2, (), [("low", w*o[0])])]
    else: base += spun(F, "N0", Line(o, lo), w); N = [Face(band(o, lo), ends(o, lo), [("low", w*o[0]), ("lowest", w*lo[0])])]
    face = lambda s: Face(band(o, pt(s)) if kind == "cone" else {"ball": lambda: w*q0*(pt(s)[1]-o[1]), "ring": lambda: w*(c0*s+q0*(pt(s)[1]-o[1]))}[kind](), ends(o, pt(s)), [("low", w*o[0]), ("high", w*pt(s)[0])]); f = r(.1, .9)
    return dict(base=base, names=["S", "N0"], first=face(l), rebuilt=None, place=l, kept=N, at=[F.p(L3(*(mk(0, l).p(.5) if kind == "cone" else pt(.5*l)), r(.1, .9)*w))], near=lambda e: [F.p(L3(*pt(l+e), f*w))], d=d, T=T, pull=lambda e: None, tol=3e-4, fixed=True,
                target=lambda D, name="Tg", e=None: spun(F, name, mk(l+(d if e is None else e), l+T), w), axes=dict(target="on its surface", curve=kind+(" full" if w == TAU else ""), neighbours=1, on=how))


FAMILIES = dict(flat=flat, hole=hole, hook=hook, wall=wall, turned=turned); ROUND = ["flat", "wall", "flat", "hole", "turned", "flat", "wall", "hook"]


def choose(i, seed, families):
    rng = random.Random(f"{seed}/{i}"); fam = families[i % len(families)]; size = rng.choice([.5, 5, 20, 80, 400, 3000]); place = rng.choice(["origin", "turned", "far"])
    turn = vary.rotation(rng.uniform(10, 350), [rng.gauss(0, 1) for _ in range(3)]) if place != "origin" else None
    F = Frame(turn, [rng.uniform(-1, 1)*4000 for _ in range(3)] if place == "far" else (0, 0, 0)); c = FAMILIES[fam](rng, size, F); d = c["d"]
    sh = abs(d)/size; c["axes"] = dict(kind=fam, size=size, place=place, sign="0" if not d else "+" if d > 0 else "-", share=min((.0005, .02, .1, .3), key=lambda x: abs(math.log(x/sh))) if d else 0, order=rng.choice(["g1", "g2", "g2", "g3"]), **c["axes"])
    c["edge"] = c["axes"]["edge"] = c["axes"]["on"]; c["i"], c["size"], c["eps"] = i, size, 1e-7*size; c["order"] = c["axes"]["order"]; order = c["names"][:]; c["stitched"] = "S first"
    if len(order) > 1 and rng.random() < .3: rng.shuffle(order)
    c["body"] = order[0]; c["axes"]["stitched"] = "S first" if order[0] == "S" else "another first"; c["sheet"] = c["base"]+stitched(order); return c


def look(res, i, body):
    """(faces by name, edges as lengths) of the i-th look at the body."""
    f = [x for x in res if isinstance(x, dict) and "faces" in x and x.get("body") == body and isinstance(x["faces"], list)]; e = [x for x in res if isinstance(x, dict) and "edges" in x and x.get("body") == body and isinstance(x["edges"], list)]
    return (None, None) if len(f) <= i or len(e) <= i else ([(x["name"], x["area"]) for x in f[i]["faces"]], [x["length"] for x in e[i]["edges"]])


def once(res, i, body):
    """The length of the i-th look's edges, one that lies on another counted once (a match of a closed face alone leaves its seam open: two edges in one place)."""
    e = [x for x in res if isinstance(x, dict) and "edges" in x and x.get("body") == body and isinstance(x["edges"], list)][i]["edges"]; out = []
    for x in e:
        if not any(abs(x["length"]-y["length"]) < 1e-6*x["length"] and math.dist(x["mid"], y["mid"]) < 1e-6*x["length"] for y in out): out.append(x)
    return sum(x["length"] for x in out)


def eyes(body): return [cmd("model.faces", body=body), cmd("model.edges", body=body)]
def par(c): return [cmd("parameters.add", name="D", expression=f"{c['d']:.12g} mm")]
def script(c): return par(c)+c["sheet"]+eyes(c["body"])+c["target"](c["pull"](None))+matched(c["at"], c["near"](c["d"]), c["order"], c["body"])+eyes(c["body"])


def wanted(c, d, ref=None):
    """What a match by d must give: rebuilt area, the change of the edges' number and length, how many neighbours came apart, a crossing (None: not known)."""
    old, eps = [c["first"]]+c["kept"], c["eps"]; n0, l0, s0 = sewn(old, eps)
    if c["rebuilt"]:
        new = c["rebuilt"](c["place"]+d); n1, l1, s1 = sewn([new]+c["kept"], eps, old)
        return dict(area=new.area, dn=n1-n0, dl=l1-l0, lost=sum(b < a-eps for a, b in zip(s0[1:], s1[1:])), crosses=c.get("crosses", False))
    # no closed form: the same match on the face alone says its area and by how much its rim grew; a side that leaves its neighbour adds the edge they shared
    apart = [s0[k+1] for k in c.get("leaves", ())]; return dict(area=ref[0], dn=None, dl=ref[1]+sum(apart), lost=len(apart), crosses=None)


def said(warn):
    t = " ".join(warn); m = re.search(r"no longer joined to (?:a face|(\d+) faces) next to it", t)
    return dict(lost=(int(m.group(1) or 1) if m else 0), crosses="crosses or ends on" in t, unjoined="could not be joined" in t, unchecked="could not be checked" in t, loses="loses its other faces" in t)


def verdict(c, before, after, want, warn):
    """(class, why) of a match that built, given the two looks and what it must give."""
    (F0, E0), (F1, E1) = before, after; S = c["size"]; t = said(warn); per = sum(E0)
    if len(F1) != len(F0): return "a face is lost", f"{len(F0)} faces, now {len(F1)}"
    A0, A1 = dict(F0), dict(F1); a_first = c["first"].area if c["first"] else None
    # the rebuilt one: the face whose area is the first one's before, and the wanted one after; the rest must be the same list
    B, W = sorted(a for _, a in F0), want["area"]; rest = B[:]; first = a_first if a_first is not None else c["alone0"]; rest.pop(min(range(len(rest)), key=lambda i: abs(rest[i]-first))); left = sorted(a for _, a in F1); k = min(range(len(left)), key=lambda i: abs(left[i]-W)); got = left.pop(k)
    off = [(a, b) for a, b in zip(rest, left) if abs(a-b) > (1e-7 if c.get("polygons") else 3e-5)*a+1e-9*S*S]; tol = c.get("tol", 1e-6)
    if off: return "a kept face changed", f"areas {rest} before, {left} now; rebuilt {W} wanted"
    if abs(got-W) > tol*W+1e-9*S*S: return "the rebuilt face is another", f"{got}, by hand {W}"
    L = per+want["dl"]; more = sum(E1)-L; room = max(1e-6, c.get("tol", 1e-6))*L*3+1e-6
    seam = c["seam"](c["d"]) if c.get("seam") else 0
    if seam and abs(more-seam) < room: return "its seam stays open", f"the edges are {sum(E1)} long together, by hand {L}: the seam's {seam} counted twice"
    if more > room: return ("apart, though it runs along" if t["lost"] or t["unjoined"] else "apart, no message"), f"the edges are {sum(E1)} long together, by hand {L}: {more} counted twice"
    if more < -room: return "joined, though it does not run along", f"the edges are {sum(E1)} long together, by hand {L}"
    if t["unchecked"]: return "could not be checked", ""
    if want["lost"] and not t["lost"]: return "not said that it came apart", f"{want['lost']} neighbours by hand"
    if t["lost"] and not want["lost"]: return "said to be apart, it is not", ""
    if t["lost"] != want["lost"]: return "another number of faces said", f"{t['lost']}, by hand {want['lost']}"
    if want["crosses"] is not None and t["crosses"] != want["crosses"]: return ("crossing not said" if want["crosses"] else "said to cross, it does not"), ""
    if set(A0) != set(A1): return "names changed", f"{sorted(A0)} -> {sorted(A1)}"
    if c.get("polygons") and want["dn"] is not None and len(E1) != len(E0)+want["dn"]: return "another number of edges", f"{len(E1)}, by hand {len(E0)+want['dn']}"
    return "right", ""


def as_drawn(c, before):
    """Whether the sheet before the match has the areas and, for straight outlines, the edges it was drawn with."""
    F0, E0 = before; A = sum(f.area for f in c["kept"]); first = c["first"].area if c["first"] else c["alone0"]; a = sum(x for _, x in F0)
    if abs(a-A-first) > 1e-6*(A+first): return f"area {a}, drawn {A+first}"
    if c.get("polygons"):
        n, l, _ = sewn([c["first"]]+c["kept"], c["eps"])
        if len(E0) != n or abs(sum(E0)-l) > 1e-6*l: return f"{len(E0)} edges, {sum(E0)} long, drawn {n}, {l}"
    elif len(F0) != 1+len(c["kept"]) and not c.get("several"): return f"{len(F0)} faces, drawn {1+len(c['kept'])}"
    return ""


def alone(c, cli, timeout):
    """The same match on the picked face by itself: its area before, and area and rim after; None where it is refused."""
    only = c["base"][:next(i for i, x in enumerate(c["base"]) if x["params"].get("body_name") == "S")+1]
    r = sweep.call(cli, par(c)+only+eyes("S")+c["target"](c["pull"](None))+matched(c["at"], c["near"](c["d"]), c["order"])+eyes("S"), timeout); a, b = look(r["res"], 0, "S"), look(r["res"], 1, "S")
    if a[0]: c["alone0"] = sum(x for _, x in a[0])
    return (sum(x for _, x in b[0]), once(r["res"], 1, "S")-once(r["res"], 0, "S")) if r["s"] == "ok" and b[0] else None


def judge(c, cli, old, timeout):
    ref = None; out = {}
    if not c["rebuilt"]:
        ref = alone(c, cli, timeout)
        if ref is None: return dict(o="refused on the face alone too", t=0, why="", got=None, warn=[])
    r = sweep.call(cli, script(c), timeout); before, after = look(r["res"], 0, c["body"]), look(r["res"], 1, c["body"]); out.update(t=round(r["t"], 2), why=r["why"][:300], got=None, warn=[w[:300] for w in r["warn"][:4]])
    if r["s"] in ("timeout", "crash"): out["o"] = "hangs or crashes"
    elif before[0] is None: out["o"] = "the sheet itself is refused"
    elif as_drawn(c, before): out["o"] = "the sheet itself is not as drawn"; out["why"] = as_drawn(c, before)
    elif r["s"] == "refused": out["o"] = "refused"
    else:
        W = wanted(c, c["d"], ref); out["want"] = {k: v for k, v in W.items()}; out["got"] = dict(faces=after[0], edges=len(after[1]), length=sum(after[1])); out["o"], w = verdict(c, before, after, W, r["warn"]); out["why"] = w
    if old and out["o"] in BAD:
        o = sweep.call(old, script(c), timeout); a = look(o["res"], 1, c["body"])[0]; out["old"] = o["s"] if o["s"] != "ok" else f"builds {len(a)} face(s)"
    if out["o"] == "right" and c["i"] % 4 == 0: step_after(c, cli, out, timeout)
    if out["o"] == "right" and out["t"] > 5: out["o"] = "slow"; out["why"] = f"{out['t']} s"
    return out


def step_after(c, cli, out, timeout):
    """What a user does next: the same command again to another target, a kept face offset, and the sheet thickened as one drawn that size at once."""
    d, W = c["d"], None
    if c["rebuilt"] and not c.get("fixed") and "matched" not in c["axes"]["on"]:
        e = .6*d if d else .05*c["size"]; again = c["target"](c["pull"](e), name="Tg2")+matched(c["at"], c["near"](e), c["order"], c["body"], "Tg2")+eyes(c["body"]); r = sweep.call(cli, script(c)+again, timeout); a, b = look(r["res"], 0, c["body"]), look(r["res"], 2, c["body"]); out["next"] = "match again"
        if r["s"] != "ok": out["o"], out["why"] = "next: match again", r["why"][:300]; return
        # neighbours the first match parted stay parted from the second only if they were not beside it: only the areas are asked for
        W = c["rebuilt"](c["place"]+e).area+sum(x for _, x in a[0])-c["first"].area; G = sum(x for _, x in b[0])
        if len(b[0]) != len(a[0]) or abs(G-W) > c.get("tol", 1e-6)*W*2: out["o"], out["why"] = "next: match again", f"{len(b[0])} faces, {G} mm2, by hand {len(a[0])}, {W}"; return
    if c.get("next_offset"):
        p, A = c["next_offset"]; r = sweep.call(cli, script(c)+[cmd("surface.offset", body=c["body"], faces=[p], distance=.03*c["size"], body_name="Off")]+eyes("Off"), timeout); a = look(r["res"], 0, "Off")[0]
        if r["s"] != "ok" or abs(sum(x for _, x in a)-A) > 1e-6*A: out["o"], out["why"] = "next: offset a kept face", r["why"][:300] or f"{a}, by hand {A}"; return
    if c["axes"]["kind"] == "flat" and c["axes"]["target"] == "in its plane" and "matched" not in c["axes"]["on"] and c["rebuilt"]:
        # the same faces drawn with the floor its new length, thickened by the same CLI: the two must have one volume, or both be refused
        s = json.loads(json.dumps(c["sheet"])); x = c["place"]+d; k = next(i for i, y in enumerate(s) if y["command"].startswith("sketch.line")); s[k]["params"]["points"] = [[x if abs(u-c["place"]) < 1e-12 else u, v] for u, v in s[k]["params"]["points"]] if "points" in s[k]["params"] else None
        if s[k]["params"]["points"] is None: return
        t = [cmd("surface.thicken", bodies=[c["body"]], thickness=.01*c["size"]), M]; vol = lambda r: next((abs(y["total"]["volume_mm3"]) for y in reversed(r["res"]) if isinstance(y, dict) and "total" in y), None)
        r, q = sweep.call(cli, script(c)+t, timeout), sweep.call(cli, par(c)+s+t, timeout); out["next"] = "thicken"
        if q["s"] == "ok" and (r["s"] != "ok" or abs(vol(r)-vol(q)) > 1e-5*vol(q)): out["o"], out["why"] = "next: thicken", r["why"][:300] or f"{vol(r)} mm3, drawn at once {vol(q)}"


def by_hand(a):
    """What the release makes of the same faces in two steps, the face matched alone and then stitched to the others: does the model of what is joined agree?"""
    n = collections.Counter(); bad = []
    def one(i):
        c = choose(i, a.seed, a.families)
        if not c["rebuilt"]: return None
        B = c["base"]; k = next(j for j, x in enumerate(B) if x["params"].get("body_name") == "S")+1
        pre = par(c)+B[:k]+c["target"](c["pull"](None))+matched(c["at"], c["near"](c["d"]), c["order"])+B[k:]+stitched(c["names"])+eyes("S"); r = sweep.call(a.cli, pre, 60); f, e = look(r["res"], 0, "S")
        if r["s"] != "ok" or not f: return "refused", c, r["why"][:200], pre
        b0 = look(sweep.call(a.cli, par(c)+c["sheet"]+eyes(c["body"]), 60)["res"], 0, c["body"])
        if not b0[0]: return "the sheet is refused", c, "", pre
        W = wanted(c, c["d"]); words = (["no longer joined to "+("a face" if W["lost"] == 1 else f"{W['lost']} faces")+" next to it"] if W["lost"] else [])+(["crosses or ends on"] if W["crosses"] else [])
        o, why = verdict(c, b0, (f, e), W, words); return ("agrees" if o in ("right", "names changed") else o), c, why if o not in ("right", "names changed") else "", pre
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as e:
        for x in e.map(one, range(a.n)):
            if x: n[x[1]["axes"]["kind"], x[0]] += 1; bad += [x] if x[2] else []
    for k, v in sorted(n.items()): print(f"{v:5d}  {k[0]}: {k[1]}")
    d = a.out or os.path.join(os.path.dirname(os.path.abspath(__file__)), "runs/joined"); os.makedirs(d, exist_ok=True)
    for o, c, why, s in bad[:40]: print(o, c["i"], c["d"]/c["size"], c["axes"], why); json.dump({"commands": s}, open(f"{d}/{c['i']}.json", "w"), indent=1)
    return 0


def values(a):
    """The hand values against a release: it keeps the rebuilt face alone, whose area and rim are asked for here."""
    n = collections.Counter(); bad = []
    def one(i):
        c = choose(i, a.seed, a.families)
        if not c["rebuilt"]: ref = alone(c, a.cli, 60); return ("no closed form, "+("built alone" if ref else "refused alone"), c, "")
        r = sweep.call(a.cli, script(c), 60); b, f = look(r["res"], 0, c["body"]), look(r["res"], 1, c["body"])
        if b[0] is None: return "the sheet is refused", c, r["why"][:200]
        if as_drawn(c, b): return "the sheet is not as drawn", c, as_drawn(c, b)
        if r["s"] != "ok": return "the match is refused", c, r["why"][:200]
        w = c["rebuilt"](c["place"]+c["d"]); A, L = sum(x for _, x in f[0]), sum(f[1]); l = sum(math.dist(*e) for e in w.straight)+sum(x for _, x in w.curved)
        if len(f[0]) != 1: return "more than one face", c, str(f[0])
        if abs(A-w.area) > c.get("tol", 1e-6)*w.area: return "another area", c, f"{A}, by hand {w.area} ({(A-w.area)/w.area:.1e})"
        if abs(L-l) > 1e-4*l: return "another rim", c, f"{L}, by hand {l}"
        return "agrees", c, ""
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as e:
        for o, c, why in e.map(one, range(a.n)):
            n[c["axes"]["kind"], o] += 1
            if why: bad.append((o, c, why))
    for k, v in sorted(n.items()): print(f"{v:5d}  {k[0]}: {k[1]}")
    d = a.out or os.path.join(os.path.dirname(os.path.abspath(__file__)), "runs/values"); os.makedirs(d, exist_ok=True)
    for j, (o, c, why) in enumerate(bad[:40]): print(o, c["i"], {k: v for k, v in c["axes"].items()}, why); json.dump({"commands": script(c)}, open(f"{d}/{c['i']}.json", "w"), indent=1)
    return 0


def moved(c): return c["d"]-math.copysign(min(.3*abs(c["d"]), .015*c["size"]), c["d"] or 1)


def save(a):
    d = os.path.abspath(a.out); os.makedirs(d, exist_ok=True); out = []
    for i in range(20*a.n):
        if len(out) >= a.n: break
        c = choose(i, "saved", a.families)
        if not c["rebuilt"] or c.get("fixed") or not c["d"]: continue
        r = sweep.call(a.cli, script(c), 60, save=f"{d}/{i}.sc"); b, f = look(r["res"], 0, c["body"]), look(r["res"], 1, c["body"])
        if r["s"] != "ok" or not b[0] or as_drawn(c, b): continue
        e = moved(c); kept = sum(x for _, x in b[0])-c["first"].area; out.append(dict(i=i, file=f"{i}.sc", body=c["body"], faces=len(b[0]), axes=c["axes"], saved=sum(x for _, x in f[0]), D=e, want=c["rebuilt"](c["place"]+e).area+kept, tol=2*c.get("tol", 1e-6)))
    json.dump(out, open(d+"/saved.json", "w"), indent=1); print(len(out), "designs saved in", d); return 0


def opened(a):
    bad = 0; L = json.load(open(a.dir+"/saved.json"))
    for x in L:
        r = sweep.call(a.cli, [cmd("doc.open", path=os.path.abspath(f"{a.dir}/{x['file']}"))]+eyes(x["body"])+[cmd("parameters.change", name="D", expression=f"{x['D']:.12g} mm")]+eyes(x["body"]), 60); f, g = look(r["res"], 0, x["body"])[0], look(r["res"], 1, x["body"])[0]; w = []
        if r["s"] != "ok" or not f or not g: w.append(r["why"][:200] or "no body")
        else:
            A, B = sum(y for _, y in f), sum(y for _, y in g)
            if abs(A-x["saved"]) > 1e-6*A or any("differently" in str(y) for y in r["warn"]): w.append(f"opens as {A}, saved {x['saved']}, {r['warn']}")
            if len(g) != x["faces"] or abs(B-x["want"]) > x["tol"]*x["want"]: w.append(f"changed: {len(g)} faces, {B}, in 0.74.0 {x['faces']}, {x['want']}")
        if w: bad += 1; print("BAD", x["file"], x["axes"], "; ".join(w))
    print(f"{len(L)} opened and changed, {bad} bad"); return bad > 0


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter); p.add_argument("what", choices=["run", "values", "joined", "save", "open", "report"]); p.add_argument("args", nargs="+")
    p.add_argument("--old"); p.add_argument("--n", type=int, default=600); p.add_argument("--seed", default="1"); p.add_argument("--jobs", type=int, default=3); p.add_argument("--minutes", type=float, default=20); p.add_argument("--timeout", type=float, default=60); p.add_argument("--only"); p.add_argument("--out"); p.add_argument("--show", action="store_true")
    a = p.parse_args(); a.families = a.only.split(",") if a.only else ROUND; sweep.BAD = BAD
    if a.what == "report": return sweep.report(a.args[0].rstrip("/"), a.show)
    if a.what == "open": a.dir, a.cli = a.args[0], verify.find_cli(a.args[1]); return opened(a)
    a.cli = verify.find_cli(a.args[0])
    if a.what == "values": return values(a)
    if a.what == "joined": return by_hand(a)
    if a.what == "save": return save(a)
    old = a.old and verify.find_cli(a.old); d = (a.out or os.path.join(os.path.dirname(os.path.abspath(__file__)), "runs/match-"+time.strftime("%m%d-%H%M%S"))).rstrip("/"); os.makedirs(d, exist_ok=True); end = time.time()+60*a.minutes; f = open(d+"/cases.jsonl", "w")
    def one(i):
        if time.time() > end: return None
        c = choose(i, a.seed, a.families); r = judge(c, a.cli, old, a.timeout); r.update(i=i, axes=c["axes"], want=r.get("want"), script=script(c)); return r
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as e:
        for r in e.map(one, range(a.n)):
            if r: f.write(json.dumps(r)+"\n"); f.flush()
    f.close(); print(a.cli, "\n"+d); return sweep.report(d, a.show)


if __name__ == "__main__": sys.exit(main())

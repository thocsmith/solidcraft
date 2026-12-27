"""Plane outlines worked out without the kernel: curves with derivatives, their offsets, where they meet, and areas by Gauss quadrature.

An outline is a list of curves, counterclockwise. moved(outline, {index: distance}) gives the outline with those curves moved outward
(negative: inward) and their neighbours carried on, or cut back, to meet them; None with a reason where that has no plain answer.
"""
import math

ALONG = False      # True: on a curved face the rims beside a moved side run on along themselves, and a moved arc on its circle (#37142); False: straight (0.74.0)
G = [(-0.9602898564975363, 0.1012285362903763), (-0.7966664774136267, 0.2223810344533745), (-0.5255324099163290, 0.3137066458778873),
     (-0.1834346424956498, 0.3626837833783620), (0.1834346424956498, 0.3626837833783620), (0.5255324099163290, 0.3137066458778873),
     (0.7966664774136267, 0.2223810344533745), (0.9602898564975363, 0.1012285362903763)]


def integral(f, a, b, n=24):
    h = (b-a)/n
    return sum(w*f(a+h*(i+0.5+x/2)) for i in range(n) for x, w in G)*h/2


class Curve:
    """p(t), its first two derivatives, a..b. `goes_on`: whether it has a plain continuation past its ends. `breaks`: parameters where it is less smooth."""
    goes_on, closed, breaks = True, False, ()

    def pdd(s, t): raise NotImplementedError
    def p(s, t): return s.pdd(t)[0]

    def parts(s, a, b):
        c = [a]+[x for x in s.breaks if a < x < b]+[b]
        return list(zip(c, c[1:]))

    def sum(s, f, a=None, b=None): return sum(integral(f, x, y) for x, y in s.parts(s.a if a is None else a, s.b if b is None else b))
    def length(s, a=None, b=None): return s.sum(lambda t: math.hypot(*s.pdd(t)[1]), a, b)

    def green(s, a, b):
        def f(t): (x, y), (u, v), _ = s.pdd(t); return (x*v-y*u)/2
        return s.sum(f, a, b)

    def bend(s, t):
        _, (u, v), (uu, vv) = s.pdd(t); l = math.hypot(u, v)
        return (u*vv-v*uu)/l**3 if l > 0 else 0.0

    def turn(s): return s.sum(lambda t: s.bend(t)*math.hypot(*s.pdd(t)[1]))


class Line(Curve):
    kind = "line"
    def __init__(s, p, q): s.a, s.b, s.P, s.Q = 0.0, 1.0, p, q
    def pdd(s, t): d = (s.Q[0]-s.P[0], s.Q[1]-s.P[1]); return (s.P[0]+t*d[0], s.P[1]+t*d[1]), d, (0.0, 0.0)


class Arc(Curve):
    """Circle or ellipse arc about c, half axes r and q, the first one turned by `tilt`; angles in radians, a > b runs clockwise."""
    def __init__(s, c, r, a, b, q=None, tilt=0.0):
        s.c, s.r, s.q, s.tilt, s.a, s.b = c, r, q or r, tilt, 0.0, 1.0; s.t0, s.w = a, b-a
        s.closed = abs(abs(b-a)-2*math.pi) < 1e-12; s.kind = ("circle" if s.closed else "arc") if s.q == s.r else ("ellipse" if s.closed else "ellipse arc")
    def pdd(s, t):
        u, w = s.t0+t*s.w, s.w; c, n = math.cos(u), math.sin(u); C, N = math.cos(s.tilt), math.sin(s.tilt)
        f = lambda x, y: (C*x-N*y, N*x+C*y); x, y = f(s.r*c, s.q*n)
        return (s.c[0]+x, s.c[1]+y), f(-s.r*n*w, s.q*c*w), f(-s.r*c*w*w, -s.q*n*w*w)


class Conic(Curve):
    kind, goes_on = "conic", False
    def __init__(s, p, apex, q, rho): s.a, s.b, s.P, s.A, s.Q, s.rho = 0.0, 1.0, p, apex, q, rho
    def pdd(s, t):
        w = s.rho/(1-s.rho); b = ((1-t)**2, 2*w*t*(1-t), t*t); d = (-2*(1-t), 2*w*(1-2*t), 2*t); e = (2, -4*w, 2)
        S = [[sum(k*q for k, q in zip(z, (s.P[i], s.A[i], s.Q[i]))) for i in (0, 1)]+[sum(z)] for z in (b, d, e)]
        n, n1, n2 = S; p = [n[i]/n[2] for i in (0, 1)]; v = [(n1[i]-p[i]*n1[2])/n[2] for i in (0, 1)]
        return tuple(p), tuple(v), tuple((n2[i]-2*v[i]*n1[2]-p[i]*n2[2])/n[2] for i in (0, 1))


class Spline(Curve):
    """Control point spline with even knots, clamped at its ends (or periodic)."""
    kind, goes_on = "spline", False
    def __init__(s, pts, degree=3, periodic=False):
        d = s.d = min(degree, len(pts)-1); s.closed = periodic; s.P = list(pts)
        if periodic: s.P += s.P[:d]; n = len(s.P); s.U = [float(i) for i in range(n+d+1)]; s.kind = "closed spline"
        else: n = len(s.P); m = n-d; s.U = [0.0]*d+[float(i) for i in range(m+1)]+[float(m)]*d
        s.a, s.b = s.U[d], s.U[n]; s.breaks = tuple(x for x in sorted(set(s.U)) if s.a < x < s.b)
        s.D1 = s.lower(s.P, s.U, d); s.D2 = s.lower(s.D1[0], s.D1[1], d-1) if d > 1 else None
    @staticmethod
    def lower(P, U, d):
        return [tuple(d*(b[i]-a[i])/(U[k+d+1]-U[k+1]) if U[k+d+1] > U[k+1] else 0.0 for i in (0, 1)) for k, (a, b) in enumerate(zip(P, P[1:]))], U[1:-1]
    @staticmethod
    def at(P, U, d, t):
        n = len(P); k = d
        while k < n-1 and U[k+1] <= t: k += 1
        q = [P[j+k-d] for j in range(d+1)]
        for r in range(1, d+1):
            for j in range(d, r-1, -1):
                i = j+k-d; w = U[i+d-r+1]-U[i]; z = (t-U[i])/w if w else 0.0
                q[j] = tuple((1-z)*a+z*b for a, b in zip(q[j-1], q[j]))
        return q[d]
    def pdd(s, t):
        if s.closed: t = s.a+(t-s.a) % (s.b-s.a)
        return s.at(s.P, s.U, s.d, t), s.at(*s.D1, s.d-1, t), s.at(*s.D2, s.d-2, t) if s.D2 else (0.0, 0.0)


class Offset(Curve):
    """The curve moved by s along its right-hand normal (outward on a counterclockwise outline)."""
    def __init__(s, c, by): s.of, s.by, s.a, s.b, s.kind, s.goes_on, s.closed, s.breaks = c, by, c.a, c.b, c.kind, c.goes_on, c.closed, c.breaks
    def pdd(s, t):
        p, (u, v), _ = s.of.pdd(t); l = math.hypot(u, v); k = 1+s.by*s.of.bend(t)
        return (p[0]+s.by*v/l, p[1]-s.by*u/l), (u*k, v*k), (0.0, 0.0)
    def folds(s, a, b, n=200): return any(1+s.by*s.of.bend(a+(b-a)*i/n) <= 1e-9 for i in range(n+1))


class Carried(Curve):
    """A curve carried on past its ends straight along its tangent there, as Extend's text says it carries a trimmed plane's edges."""
    goes_on = True
    def __init__(s, c): s.of, s.a, s.b, s.kind = c, c.a, c.b, c.kind; s.breaks = (*c.breaks, c.a, c.b)
    def pdd(s, t):
        e = min(max(t, s.a), s.b)
        if e == t: return s.of.pdd(t)
        (x, y), d, _ = s.of.pdd(e); return (x+(t-e)*d[0], y+(t-e)*d[1]), d, (0.0, 0.0)
    def bend(s, t): return s.of.bend(t) if s.a <= t <= s.b else 0.0


def meet(c, d, t, u):
    """Where c, from its end t, meets d, near its start u."""
    size = max(c.length(), d.length())
    for _ in range(60):
        (x, y), (a, b), _ = c.pdd(t); (X, Y), (A, B), _ = d.pdd(u); D = -a*B+b*A
        if abs(D) < 1e-6*math.hypot(a, b)*math.hypot(A, B): return None
        e, f = X-x, Y-y; dt, du = (-e*B+f*A)/D, (a*f-b*e)/D
        dt, du = max(-.3, min(.3, dt)), max(-.3, min(.3, du)); t += dt; u += du
        if math.hypot(e, f) < 1e-12*size and abs(dt)+abs(du) < 1e-10: return t, u
    return None


def crosses(pieces, n=40):
    """Whether the closed outline of (curve, a, b) pieces crosses itself, read on chords."""
    P = [c.p(a+(b-a)*i/m) for c, a, b in pieces for m in [1 if c.kind == "line" else n] for i in range(m)]; N = len(P)
    S = [(P[i], P[(i+1) % N]) for i in range(N)]; o = lambda a, b, c: (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
    for i in range(N):
        (a, b) = S[i]; x0, x1, y0, y1 = min(a[0], b[0]), max(a[0], b[0]), min(a[1], b[1]), max(a[1], b[1])
        for j in range(i+2, N-(i == 0)):
            c, d = S[j]
            if max(c[0], d[0]) < x0 or min(c[0], d[0]) > x1 or max(c[1], d[1]) < y0 or min(c[1], d[1]) > y1: continue
            if o(a, b, c)*o(a, b, d) < 0 and o(c, d, a)*o(c, d, b) < 0: return True
    return False


def area(outline): return sum(c.green(c.a, c.b) for c in outline)


def sharp(outline, i):
    """The turn in degrees from curve i to the next one."""
    a, b = outline[i], outline[(i+1) % len(outline)]; (u, v), (x, y) = a.pdd(a.b)[1], b.pdd(b.a)[1]
    return math.degrees(math.atan2(u*y-v*x, u*x+v*y))


class Param(Curve):
    """A closed curve given by p, p' and p'' over a..b (an unrolled hole)."""
    kind, goes_on, closed = "round hole", False, True
    def __init__(s, f, a, b): s.f, s.a, s.b = f, a, b
    def pdd(s, t): return s.f(t)


def polyline(pieces, n=60): return [c.p(a+(b-a)*i/m) for c, a, b in pieces for m in [1 if c.kind == "line" else n] for i in range(m)]


def inside(p, P):
    x, y = p; w = False
    for (a, b), (c, d) in zip(P, P[1:]+P[:1]):
        if (b > y) != (d > y) and x < a+(y-b)*(c-a)/(d-b): w = not w
    return w


def clash(p, q):
    """Whether two closed outlines of pieces cross, or q is not inside p."""
    P, Q = polyline(p), polyline(q); o = lambda a, b, c: (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
    for a, b in zip(P, P[1:]+P[:1]):
        for c, d in zip(Q, Q[1:]+Q[:1]):
            if max(a[0], b[0]) < min(c[0], d[0]) or min(a[0], b[0]) > max(c[0], d[0]) or max(a[1], b[1]) < min(c[1], d[1]) or min(a[1], b[1]) > max(c[1], d[1]): continue
            if o(a, b, c)*o(a, b, d) <= 0 and o(c, d, a)*o(c, d, b) <= 0: return True
    return not inside(Q[0], P)


def green(pieces): return sum(c.green(a, b) for c, a, b in pieces)


def moved(outline, by):
    P, why = pieces(outline, by)
    return (None, why) if P is None else (green(P), None)


def holed(outline, holes, by, by_hole):
    """The area of an outline with holes (all counterclockwise), curves moved outward by `by`, and those of hole h by by_hole[h]."""
    P, why = pieces(outline, by)
    if P is None: return None, why
    H = []
    for h, m in zip(holes, by_hole):
        Q, why = pieces(h, m)
        if Q is None: return None, "hole: "+why
        if clash(P, Q): return None, "a hole meets the outline"
        for R in H:
            if clash(Q, R) or inside(polyline(Q)[0], polyline(R)): return None, "two holes meet"
            if not clash(R, Q): return None, "a hole in a hole"
        H.append(Q)
    return green(P)-sum(map(green, H)), None


def first_cross(c, d, end, n=200):
    """The first place along d (from its start, or with end=1 back from its end) where the moved curve c, carried on a little, crosses it: (t, u) or None."""
    L = c.b-c.a; T = [c.a-L+3*L*i/(3*n) for i in range(3*n+1)] if c.kind == "line" or isinstance(getattr(c, "of", None), Carried) else [c.a+L*i/n for i in range(n+1)]
    if c.kind == "line": T = [c.a-3*L, c.b+3*L]
    P = [c.p(t) for t in T]; U = [d.a+(d.b-d.a)*i/n for i in range(n+1)]; U = U[::-1] if end else U; Q = [d.p(u) for u in U]
    for u, v, a, b in zip(U, U[1:], Q, Q[1:]):
        for t, w, p, q in zip(T, T[1:], P, P[1:]):
            r, s, e = (b[0]-a[0], b[1]-a[1]), (q[0]-p[0], q[1]-p[1]), (p[0]-a[0], p[1]-a[1]); D = r[0]*s[1]-r[1]*s[0]
            if D == 0: continue
            x, y = (e[0]*s[1]-e[1]*s[0])/D, (e[0]*r[1]-e[1]*r[0])/D
            if 0 <= x <= 1 and 0 <= y <= 1: return meet(c, d, t+y*(w-t), u+x*(v-u))
    return None


def pieces(outline, by, dropped=False):
    """([(curve, from, to)], None), or (None, why not). A side beside one pulled back is cut where the two meet, and dropped where it is shorter than that."""
    if not any(by.values()): return [(c, c.a, c.b) for c in outline], None
    n = len(outline); given = outline
    outline = [Carried(c) if n > 1 and c.kind != 'line' and not isinstance(c, Carried) and not (ALONG and by.get(i) and c.goes_on) else c for i, c in enumerate(outline)]; C = [Offset(c, by[i]) if by.get(i) else c for i, c in enumerate(outline)]
    if n == 1:
        if C[0].folds(C[0].a, C[0].b): return None, "folds"
        return (None, "crosses itself") if crosses([(C[0], C[0].a, C[0].b)], 160) else ([(C[0], C[0].a, C[0].b)], None)
    without = lambda k: pieces([c for i, c in enumerate(given) if i != k], {i-(i > k): d for i, d in by.items()}, True) if n > 2 else (None, "a side is used up")
    lo, hi = [c.a for c in C], [c.b for c in C]
    for i in range(n):
        j = (i+1) % n
        if C[i] is outline[i] and C[j] is outline[j]: continue
        smooth = abs(sharp(outline, i)) < 0.5
        if smooth and by.get(i) == by.get(j): continue          # both moved alike: the joint stays where it is
        m = None
        if smooth or dropped:
            if by.get(i) and by.get(j): return None, "two moved apart at a smooth joint"
            k, moved_first = (i, True) if by.get(i) else (j, False)
            if by[k] > 0: return None, "a smooth neighbour"
            m = first_cross(C[k], C[j] if moved_first else C[i], 0 if moved_first else 1)
            if not m:
                q = j if moved_first else i; (x, y), (u, v), _ = C[k].pdd(C[k].b if moved_first else C[k].a); far = outline[q].p(outline[q].b if moved_first else outline[q].a)
                if (far[0]-x)*v-(far[1]-y)*u > 0: return without(q)
                return None, "a smooth neighbour never met"
            if not moved_first: m = m[::-1]
        else: m = meet(C[i], C[j], C[i].b, C[j].a)
        if not m: return None, "no corner"
        hi[i], lo[j] = m
        a, b = C[i].pdd(m[0])[1], C[j].pdd(m[1])[1]; turn = abs(math.degrees(math.atan2(a[0]*b[1]-a[1]*b[0], a[0]*b[0]+a[1]*b[1])))
        if not smooth and (turn < 31 or turn > 149): return None, "a flat corner"
    for i, (c, a, b) in enumerate(zip(C, lo, hi)):
        if b <= a and not by.get(i): return without(i)
        if b <= a: return None, "a side is used up"
        if by.get(i) and c.kind != "line" and (a < c.a-1e-9 or b > c.b+1e-9) and (by.get((i+1) % n) or by.get(i-1 if i else n-1)): return None, "a moved curve past its own end"
        if not c.goes_on and (a < c.a-1e-9 or b > c.b+1e-9): return None, "a spline would have to go on"
        if isinstance(c, Offset) and c.folds(a, b): return None, "folds"
    P = list(zip(C, lo, hi))
    return (None, "crosses itself") if crosses(P) else (P, None)

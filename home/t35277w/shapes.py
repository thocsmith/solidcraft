"""Sheets and picks for case files, so that nobody writes them again. Every function returns a list of commands; add the lists.

  from shapes import *
  g = flat("Floor", -20, 20, 0, 30) + wall("Wall", (0, 0), (0, 30), 2, 12, lean=15)
  write("cases.json", [case("leaning wall", g + trim(("Wall", [..]), ("Floor", [..]), extend=True), area=1234.5, how="20*30 + ...")])
"""
import json, math

X, Y, Z = [1, 0, 0], [0, 1, 0], [0, 0, 1]


def cmd(command, **params): return {"command": command, "params": params}
def case(name, commands, how=None, allow=None, tol=None, vary=None, **want):
    """want: area, areas, volume, volumes, faces, edges, bodies, warning, refused (see SKILL.md); how: the arithmetic behind it."""
    if how: want["how"] = how
    return {k: v for k, v in dict(name=name, commands=commands, want=want, allow=allow, tol=tol, vary=vary).items() if v or v == []}
def write(path, cases): json.dump({"cases": cases}, open(path, "w"), indent=1)


def drawn(name, origin, x, y, curves, after):
    return [cmd("sketch.create", name="S"+name, plane=dict(origin=origin, x_dir=x, y_dir=y))]+curves+[cmd("sketch.finish"), after]


def sheet(name, points, origin=(0, 0, 0), x=X, y=Y, holes=()):
    """A flat sheet with the outline `points` (2D, in the plane) and round holes (cx, cy, r). A notch is part of the outline."""
    c = [cmd("sketch.line", points=[list(p) for p in points], closed=True)]
    c += [cmd("sketch.circle.center", center=[a, b], radius=r) for a, b, r in holes]
    return drawn(name, list(origin), x, y, c, cmd("surface.patch", sketch="S"+name, body_name=name, **({"profiles": [0]} if holes else {})))


def flat(name, x0, x1, y0, y1, z=0, holes=()):
    return sheet(name, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)], (0, 0, z), holes=holes)


def wall(name, p, q, z0, z1, z2=None, lean=0, holes=()):
    """An upright flat sheet over the line p-q, from z0 to z1 (z2: its height at q, when unequal), leaning by `lean` degrees about that line."""
    dx, dy = q[0]-p[0], q[1]-p[1]; l = math.hypot(dx, dy); a = math.radians(lean); s, c = math.sin(a), math.cos(a)
    return sheet(name, [(0, z0), (l, z0), (l, z1 if z2 is None else z2), (0, z1)], (p[0], p[1], 0), [dx/l, dy/l, 0], [dy/l*s, -dx/l*s, c], holes)


def swept(name, curves, ids, z0, z1):
    """Curves drawn in the XY plane, extruded from z0 to z1 (a sheet of one face a curve)."""
    return drawn(name, [0, 0, z0], X, Y, curves, cmd("surface.extrude", sketch="S"+name, distance=z1-z0, body_name=name, curves=ids))


def arc_wall(name, centre, r, a0, a1, z0, z1):
    s = [centre[0]+r*math.cos(math.radians(a0)), centre[1]+r*math.sin(math.radians(a0))]
    return swept(name, [cmd("sketch.arc.center_point", center=list(centre), start=s, sweep=a1-a0, id="s1")], ["s1"], z0, z1)


def spline_wall(name, points, z0, z1):
    return swept(name, [cmd("sketch.spline.fit_point", points=[list(p) for p in points])], ["s1"], z0, z1)


def bent_wall(name, points, z0, z1, radius=0):
    """A sheet over a polyline, one face a side; with a radius its corners are filleted (one more face each)."""
    if not radius: return swept(name, [cmd("sketch.line", points=[list(p) for p in points], closed=False)], [f"l{i+1}" for i in range(len(points)-1)], z0, z1)
    c, ids, at = [], [], list(points[0])
    def add(n, **k): ids.append(f"s{len(ids)+1}"); c.append(cmd(n, id=ids[-1], **k))
    def line(a, b): ids.append(f"l{sum(i[0] == 'l' for i in ids)+1}"); c.append(cmd("sketch.line", points=[a, b], closed=False))
    for a, b, d in zip(points, points[1:], points[2:]):
        u = [(p-q)/math.dist(a, b) for p, q in zip(a, b)]; v = [(p-q)/math.dist(d, b) for p, q in zip(d, b)]
        half = math.acos(max(-1, min(1, u[0]*v[0]+u[1]*v[1])))/2; t = radius/math.tan(half)
        m = [p+q for p, q in zip(u, v)]; l = math.hypot(*m); far = radius/math.sin(half)-radius
        p, q = [b[i]+t*u[i] for i in (0, 1)], [b[i]+t*v[i] for i in (0, 1)]
        line(at, p); add("sketch.arc.three_point", start=p, end=q, through=[b[i]+far*m[i]/l for i in (0, 1)]); at = q
    line(at, list(points[-1]))
    return swept(name, c, ids, z0, z1)


def trim(*picks, extend=False, stitch=False, **more):
    """Mutual trim of (body, point to keep) picks: two, or a list of three or more."""
    (a, ka), rest = picks[0], picks[1:]; one = len(rest) == 1
    return [{"command": "surface.trim", "params": {"body": a, "with": rest[0][0] if one else [r[0] for r in rest], "keep": list(ka),
             "keep_with": list(rest[0][1]) if one else [list(r[1]) for r in rest], "extend": extend, "stitch": stitch, **more}}]


def fillet(a, b, radius, extend=False, **more):
    return [cmd("surface.fillet", a=dict(body=a[0], point=list(a[1])), b=dict(body=b[0], point=list(b[1])), radius=radius, extend=extend, **more)]

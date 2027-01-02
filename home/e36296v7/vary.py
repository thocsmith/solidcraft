"""Makes the standard variants of a case: a changed script and the hand values that go with it.

variants(case, kinds) -> [(case, None) or (name, why it can't be made)]. What it doesn't know how to change it refuses to guess.
"""
import copy, math, re

KINDS = ("order", "small", "large", "turn", "far", "undo", "saved")
SMALL, LARGE, TURN, FAR = 0.01, 100.0, (37.0, (1.0, 2.0, 3.0)), (10000.0, -7000.0, 3000.0)
LENGTH = set("""distance distance2 radius radius2 diameter length width height depth offset tolerance tolerance_mm thickness thickness2
 spacing gap start_offset level top_radius max_thickness major minor size start end chord to_offset""".split())
PLAIN = set("""min_aspect angle angle2 sweep taper degree count index profiles crown weights knots samples spans rows columns u v feature
 profile faces edges face edge order points_per_edge sketch""".split())
POINT = set("""keep keep_with point points origin corner base center position edges faces face edge control_points from to through start end at
 p0 p1 path vertex circle""".split())
PLURAL = {"edges", "faces"}               # [3, 4, 5] is a list of indices here, not a point
VECTOR = {"translate", "by"}
DIRECTION = {"x_dir", "y_dir", "normal", "dir", "direction", "axis", "pull"}
NAMED = {"XY": ([1, 0, 0], [0, 1, 0]), "XZ": ([1, 0, 0], [0, 0, -1]), "YZ": ([0, 1, 0], [0, 0, 1])}
NAMED.update(TOP=NAMED["XY"], FRONT=NAMED["XZ"], RIGHT=NAMED["YZ"])
AXES = {"X": [1, 0, 0], "Y": [0, 1, 0], "Z": [0, 0, 1]}
LOOK = ("view.", "appearance.", "camera.", "inspect.", "model.")
# commands whose result hangs on the world's axes in a way only a rewrite could turn
AXIS_BOUND = {"solid.box", "solid.cone", "solid.torus", "solid.sphere", "solid.mirror"}
TURNABLE = ("sketch.", "surface.", "inspect.", "model.", "edit.", "parameters.", "solid.extrude", "solid.revolve", "solid.fillet",
            "solid.chamfer", "solid.combine", "solid.remove", "solid.move", "solid.draft", "solid.split_face", "solid.loft", "solid.shell",
            "solid.offset_face", "solid.cylinder", "solid.hole")
SHIFTABLE = TURNABLE + ("solid.box", "solid.cone", "solid.torus", "solid.sphere")


class CannotVary(Exception):
    pass


def is_num(v): return isinstance(v, (int, float)) and not isinstance(v, bool)
def cross(a, b): return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]


def rotation(deg, axis):
    l = math.sqrt(sum(x*x for x in axis)); x, y, z = (a/l for a in axis); c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg)); k = 1-c
    return [[c+x*x*k, x*y*k-z*s, x*z*k+y*s], [y*x*k+z*s, c+y*y*k, y*z*k-x*s], [z*x*k-y*s, z*y*k+x*s, c+z*z*k]]


class Change:
    """Scale by k, then turn by R, then move by t."""
    def __init__(s, k=1.0, turn=None, t=(0, 0, 0)):
        s.k, s.t, s.turned = k, t, turn is not None
        s.R = rotation(*turn) if turn else [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
        s.rigid = s.turned or any(t)

    def direction(s, v):
        if not all(is_num(x) for x in v): raise CannotVary("a direction with expressions")
        return [sum(r[i]*v[i] for i in range(3)) for r in s.R] if s.turned else v

    def vector(s, v):
        if not s.rigid: return [s.length(x) for x in v]
        return [s.k*x for x in s.direction(v)]

    def point(s, v): return [a+b for a, b in zip(s.vector(v), s.t)] if s.rigid else s.vector(v)

    def length(s, v):
        if s.k == 1: return v
        if is_num(v): return v*s.k
        if re.fullmatch(r"[\d.eE+\-*/() ]+(mm|cm|m|in)?\s*", v): return f"({v.strip()}) * {s.k:g}"
        if re.fullmatch(r"[a-z_]+", v): return v      # a word such as "reach": a script with parameters was refused earlier
        raise CannotVary(f"the length {v!r}")

    def walk(s, v, key, flat):
        """flat: inside a sketch, where turning and moving change nothing."""
        if v is None or isinstance(v, bool): return v
        if isinstance(v, str):
            if key in LENGTH: return s.length(v)
            if s.rigid and not flat and v.upper() in NAMED: return s.plane(v)
            if s.rigid and not flat and key == "axis" and v in AXES: return {"origin": s.point([0, 0, 0]), "dir": s.direction(AXES[v])}
            return v
        if is_num(v):
            if key in LENGTH: return s.length(v)
            if key in PLAIN or s.k == 1: return v
            raise CannotVary(f"the number `{key}`")
        if isinstance(v, dict):
            if set(v) == {"x", "y", "z"}: return s.walk([v["x"], v["y"], v["z"]], key, flat)
            return {a: s.walk(b, a, flat) for a, b in v.items()}
        if v and all(is_num(x) for x in v) or len(v) == 3 and key in POINT | VECTOR and all(is_num(x) or isinstance(x, str) for x in v):
            if key in PLURAL or key in PLAIN - POINT: return v
            if key == "at" and len(v) == 2: return v                      # a control point's place in the net
            if key in DIRECTION and len(v) == 3: return s.direction(v)
            if flat or len(v) == 2:
                if key in POINT | VECTOR | LENGTH: return [s.length(x) for x in v]
            elif len(v) == 3:
                if key in POINT: return s.point(v)
                if key in VECTOR: return s.vector(v)
            if key in LENGTH: return [s.length(x) for x in v]
            raise CannotVary(f"the numbers of `{key}`")
        return [s.walk(x, {"edges": "edge", "faces": "face"}.get(key, key), flat) for x in v]

    def plane(s, name):
        x, y = NAMED[name.upper()]
        return {"origin": s.point([0, 0, 0]), "x_dir": s.direction(x), "y_dir": s.direction(y)}

    def command(s, c):
        n, p = c["command"], copy.deepcopy(c.get("params") or {})
        if s.k != 1 and n.startswith("parameters."): raise CannotVary("parameters: their unit isn't known")
        if s.rigid and n.startswith(("component.", "occurrence.", "joint.")): raise CannotVary("components")
        if s.rigid and not n.startswith(TURNABLE if s.turned else SHIFTABLE): raise CannotVary(f"{n}")
        if s.turned and n in AXIS_BOUND: raise CannotVary(f"{n} stands along the world's axes (draw and extrude it instead)")
        if s.rigid and n == "sketch.create":
            pl = p.get("plane")
            if isinstance(pl, str) and pl.upper() in NAMED: x, y = NAMED[pl.upper()]; pl = {"origin": [0, 0, 0], "x_dir": x, "y_dir": y}
            if not (isinstance(pl, dict) and "x_dir" in pl and "y_dir" in pl): raise CannotVary("a sketch on a face or a construction plane")
            pl = dict(pl); pl.pop("normal", None); o = pl.get("origin") or [0, 0, 0]
            if p.get("flip") or p.get("frame"): raise CannotVary("a flipped sketch or one in a component's frame")
            off = p.pop("offset", 0)
            if not is_num(off) or not all(is_num(x) for x in o): raise CannotVary("a sketch plane given by expressions")
            z = cross(pl["x_dir"], pl["y_dir"]); l = math.sqrt(sum(q*q for q in z))
            p["plane"] = {"origin": s.point([a+off*b/l for a, b in zip(o, z)]), "x_dir": s.direction(pl["x_dir"]), "y_dir": s.direction(pl["y_dir"])}
            return {"command": n, "params": p}
        if s.rigid and n in ("solid.cylinder", "solid.cone"):
            a = p.get("axis", "Z"); p["axis"] = AXES[a] if isinstance(a, str) else a; p.setdefault("base", [0, 0, 0])
        if s.rigid and n in SHIFTABLE and n in AXIS_BOUND - {"solid.mirror"} and not {"corner", "center", "base"} & set(p):
            p["corner" if n == "solid.box" else "base" if n == "solid.cone" else "center"] = [0, 0, 0]
        if s.rigid and n == "solid.move" and "angle" in p and not ("axis" in p and "origin" in p): raise CannotVary("solid.move about a default axis")
        flat = n.startswith("sketch.") and "3d" not in n and not {"refs", "face"} & set(p)
        return {"command": n, "params": {a: s.walk(b, a, flat) for a, b in p.items()}}


def names_in(v):
    if isinstance(v, str): return {v}
    return set().union(set(), *(names_in(x) for x in (v.values() if isinstance(v, dict) else v))) if isinstance(v, (dict, list)) else set()


def swapped(cmds):
    """The last command that takes its picks in some order, with the order changed: two swapped, of a list the last one first."""
    for i in range(len(cmds)-1, -1, -1):
        n, p = cmds[i]["command"], copy.deepcopy(cmds[i].get("params") or {})
        if n == "surface.trim" and "with" in p:
            w, kw = p["with"], p.get("keep_with")
            if kw is None or "face" in p: raise CannotVary("a trim without keep_with")
            if isinstance(w, str): w, one = [w], True
            else: one = False
            ks = [kw] if one or (len(w) == 1 and is_num(kw[0])) else kw
            if len(ks) != len(w): raise CannotVary("keep_with doesn't fit the list")
            bodies, keeps = [p["body"]]+w, [p["keep"]]+ks; bodies, keeps = bodies[-1:]+bodies[:-1], keeps[-1:]+keeps[:-1]
            p["body"], p["keep"] = bodies[0], keeps[0]
            p["with"], p["keep_with"] = (bodies[1], keeps[1]) if one else (bodies[1:], keeps[1:])
        elif n in ("surface.fillet", "surface.chamfer") and "a" in p and "b" in p:
            if p.get("trim", "both") == "first": raise CannotVary("trim: first")
            p["a"], p["b"] = p["b"], p["a"]
            if "distance2" in p: p["distance"], p["distance2"] = p["distance2"], p["distance"]
        elif n == "surface.stitch" and len(p.get("bodies") or []) > 1: p["bodies"] = p["bodies"][::-1]
        else: continue
        later = [c for c in cmds[i+1:] if not c["command"].startswith(LOOK)]
        used = names_in([p.get(k) for k in ("body", "with", "bodies", "a", "b")])
        if any(names_in(c.get("params") or {}) & used for c in later): raise CannotVary("a later step names one of the picked bodies")
        return cmds[:i]+[{"command": n, "params": p}]+cmds[i+1:]
    raise CannotVary("no command with a pick order")


def scaled_want(want, k):
    want = copy.deepcopy(want); up = lambda v, q: {a: b*q for a, b in v.items()} if isinstance(v, dict) else [b*q for b in v] if isinstance(v, list) else v*q
    for key, q in (("area", k*k), ("areas", k*k), ("volume", k**3), ("volumes", k**3)):
        if want.get(key) is not None: want[key] = up(want[key], q)
    return want


def variants(case, kinds):
    out = []
    for kind in kinds:
        c = copy.deepcopy(case); c["name"] = f"{case['name']}~{kind}"; c["of"], c["kind"], c["scale"] = case["name"], kind, 1.0
        if kind in ("small", "large", "turn", "far"): (c.get("want") or {}).pop("reach", None)      # told where the case itself lies
        cmds = [x for x in c["commands"] if not x["command"].startswith(("view.", "appearance.", "camera."))]
        try:
            if case.get("in") and kind != "undo": raise CannotVary("a case that starts from a file")
            if kind in ("small", "large"):
                k = SMALL if kind == "small" else LARGE; T = Change(k); cmds = [T.command(x) for x in cmds]
                c["scale"] = k; c["want"] = scaled_want(c.get("want") or {}, k)
            elif kind == "turn": T = Change(turn=TURN); cmds = [T.command(x) for x in cmds]
            elif kind == "far": T = Change(t=FAR); cmds = [T.command(x) for x in cmds]
            elif kind == "order":
                cmds = swapped(cmds); w = c.get("want") or {}
                for key in ("areas", "volumes"):       # a stitched body takes the first pick's name
                    if isinstance(w.get(key), dict): w[key] = list(w[key].values()); w["among"] = True    # the bodies it doesn't name may be there too
            elif kind == "undo":
                M = {"command": "inspect.measure", "params": {}}
                cmds = [x for x in cmds if not x["command"].startswith(LOOK)]
                if not cmds or cmds[-1]["command"].startswith(("sketch.", "edit.")): raise CannotVary("the last step isn't a feature")
                cmds = cmds[:-1]+[M, cmds[-1], M, {"command": "edit.undo", "params": {}}, M, {"command": "edit.redo", "params": {}}, M]
            elif kind != "saved": raise CannotVary("an unknown variation")
        except CannotVary as e: out.append((c["name"], f"{e}")); continue
        c["commands"] = cmds; out.append((c, None))
    return out

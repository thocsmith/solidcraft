#!/usr/bin/env python3
"""sweep.py CLI [N] [SEED]: moves a flat face of random open sheets (a part-turn ring, a box with one rounded corner, a slab
with an elliptic side; one or two curved walls deleted) and compares the area with the formula. Standard library only."""
import json, math, os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from math import pi, cos, sin, radians

C = lambda c, **p: {"command": c, "params": p}


def slab(curves, h, body="A"):
    return [C("sketch.create", plane="XY", name="S"), *curves, C("sketch.finish"),
            C("solid.extrude", sketch="S", distance=h, operation="new", body_name=body)]


def ring(ri, ro, a0, th, h, gone, d):
    p = lambda r, a: [r * cos(a), r * sin(a)]
    a1, am = a0 + th, a0 + th / 2
    cur = [C("sketch.arc.center_point", center=[0, 0], start=p(ro, a0), end=p(ro, a1), clockwise=False),
           C("sketch.line", points=[p(ro, a1), p(ri, a1)]),
           C("sketch.arc.center_point", center=[0, 0], start=p(ri, a0), end=p(ri, a1), clockwise=False),
           C("sketch.line", points=[p(ri, a0), p(ro, a0)])]
    walls = {"inner": ri, "outer": ro}
    picks = [[*p(walls[g], am), h / 2] for g in gone]
    top = [*p((ri + ro) / 2, am), h]
    area = th * (ro * ro - ri * ri) + 2 * (ro - ri) * (h + d) + sum(r * th * (h + d) for g, r in walls.items() if g not in gone)
    return slab(cur, h) + [C("face.delete", faces=picks, heal=False, body="A"),
                           C("solid.offset_face", faces=[top], distance=d, body="A")], area


def box(l, w, h, r, d):
    k = r * (1 - math.sqrt(.5))
    return [C("solid.box", corner=[0, 0, 0], length=l, width=w, height=h, operation="new", body_name="A"),
            C("solid.fillet", edges=[[0, 0, h / 2]], radius=r),
            C("face.delete", faces=[[k, k, h / 2]], heal=False, body="A"),
            C("solid.offset_face", faces=[[l * .7, w * .7, h]], distance=d, body="A")], \
        2 * (l * w - (1 - pi / 4) * r * r) + (h + d) * (2 * l + 2 * w - 2 * r)


def cases(n, seed):
    g = random.Random(seed)
    for i in range(n):
        s = g.choice([.1, 1, 1, 10])
        if i % 3 < 2:
            ri = g.uniform(3, 60); ro = ri + g.uniform(2, 60); h = g.uniform(3, 60); th = radians(g.uniform(30, 330))
            d = g.choice([-1, 1]) * g.uniform(.05, .8) * h
            gone = g.choice([["inner"], ["inner"], ["outer"], ["inner", "outer"]])
            yield (f"ring {i} x{s} {'+'.join(gone)} {math.degrees(th):.0f} deg", *ring(ri * s, ro * s, g.uniform(0, 2 * pi), th, h * s, gone, d * s))
        else:
            l, w, h = g.uniform(20, 400), g.uniform(20, 300), g.uniform(5, 150)
            r = g.uniform(.01, .9) * min(l, w); d = g.choice([-1, 1]) * g.uniform(.05, .8) * h
            yield (f"box {i} x{s}", *box(l * s, w * s, h * s, r * s, d * s))


def run(cli, commands):
    with tempfile.TemporaryDirectory() as t:
        f, o = os.path.join(t, "s.json"), os.path.join(t, "o.json")
        json.dump({"commands": commands + [C("inspect.measure")]}, open(f, "w"))
        try: r = subprocess.run([cli, "run", f, "--results", "--quiet", "--json-out", o, "--param-check", "strict"], capture_output=True, text=True, timeout=120)
        except subprocess.TimeoutExpired: return None, "timeout"
        try: out = json.load(open(o))
        except Exception: return None, r.stderr[-300:]
        if r.returncode: return None, str(out["error"] if isinstance(out, dict) and "error" in out else r.stderr)[-400:]
        return out[-1] if isinstance(out, list) else out["results"][-1], ""


def main():
    cli, n, seed = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 300, int(sys.argv[3]) if len(sys.argv) > 3 else 1
    todo = [("reviewer's box", *box(400, 300, 150, 116.6789, -11.8342)), ("reviewer's small box", *box(40, 30, 15, .6356, 2.3124)), *cases(n, seed)]
    with ThreadPoolExecutor(max(1, (os.cpu_count() or 2))) as ex: got = list(ex.map(lambda c: run(cli, c[1]), todo))
    built = wrong = 0
    kinds = {}
    for (name, cmds, area), (m, why) in zip(todo, got):
        kind = "box" if "box" in name else "ring " + name.split()[3]
        k = kinds.setdefault(kind, [0, 0, 0]); k[0] += 1
        if m is None: k[2] += 1; print("REFUSED", name, "|", why.replace("\n", " ")[-260:]); continue
        a = m.get("total_area_mm2") or sum(b["area_mm2"] for b in m["bodies"])
        built += 1
        if abs(a - area) > 1e-6 * area: wrong += 1; k[1] += 1; print("WRONG", name, a, "for", area, "off by", a - area)
    print(f"{len(todo)} moves, {built} built, {wrong} wrong"); print("kind: moves, wrong, refused:", kinds)
    sys.exit(bool(wrong) or built < len(todo))


if __name__ == "__main__": main()

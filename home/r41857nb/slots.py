"""slots.py CLI OUT [BASE]: midsurfaces of plates with slots under their walls, made with CLI. With BASE (0.75.0's results)
it fails where a part 0.75.0 builds is refused, where the area is not the one worked out, or is nearer 0.75.0's."""
import json, random, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

W, T, H = 90, 4, 20


def box(corner, size, op=None):
    p = dict(corner=corner, length=size[0], width=size[1], height=size[2])
    p.update(dict(operation=op, targets=["P"]) if op else dict(body_name="P"))
    return dict(command="solid.box", params=p)


def wall(x0, x1, y, h=H):
    return box([x0, y, T], [x1 - x0, 4, h], "join")


def part(kind, slots, walls, turn, want):
    cmds = [box([0, 0, 0], [W, W, T])]
    cmds += [box([x, y, -1], [l, w, T + 2], "cut") for x, y, l, w in slots] + walls
    if turn:
        axis, angle, origin = turn
        cmds.append(dict(command="solid.move", params=dict(bodies=["P"], axis=axis, angle=angle, origin=origin)))
    cmds.append(dict(command="surface.midsurface", params=dict(body="P", max_thickness=5, min_aspect=3, body_name="Mid")))
    cmds.append(dict(command="inspect.measure", params={}))
    return dict(kind=kind, want=want, commands=cmds)


def parts():
    r = random.Random(41857)
    out = []

    def slots_for(y, n):
        xs, found = sorted(r.sample(range(8, 80, 13), n)), []
        for x in xs:
            low = r.randint(3, 12)
            found.append((x, y - low, r.randint(4, 9), low + 4 + r.randint(3, 12)))
        return found

    def on(x0, x1, slots):
        a, b = max(x0, 0), min(x1, W)
        return b - a - sum(max(0, min(b, s[0] + s[2]) - max(a, s[0])) for s in slots)

    kinds = {
        "past one end": lambda: (-r.randint(1, 25), r.choice([86, 87, 88, 89])),
        "level with one end": lambda: (0, r.choice([86, 87, 88])),
        "past the far end": lambda: (r.choice([1, 2, 3, 4]), W + r.randint(1, 25)),
        "past both ends": lambda: (-r.randint(1, 25), W + r.randint(1, 25)),
        "level with both ends": lambda: (0, W),
        "ends in a slot": None,
        "ends at a slot": None,
        "slot open at the side": lambda: (-r.randint(1, 25), r.choice([86, 87, W + 5])),
        "slot under half the wall": lambda: (-r.randint(1, 25), r.choice([86, 87, W + 5])),
        "two crossing": lambda: (-10, r.choice([86, W + 10])),
    }
    for kind, ends in kinds.items():
        for i in range(24):
            y, n = r.randint(18, 60), 1 + i % 3
            slots = slots_for(y, n)
            if ends is None:
                last = slots[-1]
                x0, x1 = r.choice([0, -r.randint(1, 25)]), last[0] + (r.randint(1, last[2]) if kind == "ends in a slot" else 0)
            else:
                x0, x1 = ends()
            if kind == "slot open at the side":
                x, low, l, w = slots[0]
                slots[0] = (x, -1, l, low + w + 1)
            holes = sum(l * (min(W, a + w) - max(0, a)) for _, a, l, w in slots)
            want = W * W - holes + (x1 - x0) * H + 2 * on(x0, x1, slots)
            walls = [wall(x0, x1, y)]
            if kind == "slot under half the wall":
                slots = [(x, y - 11, l, 13) if r.random() < 0.5 else (x, y + 2, l, 13) for x, _, l, _ in slots]
                # half the wall's foot is on the plate all along
                want = W * W - 13 * sum(s[2] for s in slots) + (x1 - x0) * H + 2 * (min(x1, W) - max(x0, 0))
            if kind == "two crossing":
                # past the last slot
                walls.append(box([82, -10, T], [4, W + 20, r.choice([H, H + 8])], "join"))
                want = None
            turn = None
            if i % 4:
                axis = [r.randint(-3, 3), r.randint(-3, 3), r.choice([-2, -1, 1, 2])]
                turn = (axis, r.randint(3, 177), [r.randint(-50, 50) for _ in range(3)])
            out.append(part(kind, slots, walls, turn, want))
    # Two plates in line under one wall, and crossing walls of different height with slots on both sides, or cut
    # through the wall's foot too, after it is joined.
    for kind in ("two plates in line", "crossing, slots both sides", "slots through the wall's foot"):
        for i in range(36):
            n, l = 1 + i % 3, r.randint(4, 8)
            y = r.randint(18, 60)
            cut = lambda xs, h=T + 1: [box([x, y - 8, -1], [l, 20, h], "cut") for x in xs]
            first, second = sorted(r.sample((6, 16, 26, 50, 60, 72), n)), sorted(r.sample((6, 16, 26, 50, 60, 72), n))
            if kind == "two plates in line":
                gap = r.randint(5, 25)
                x0, x1 = -r.randint(0, 15), 2 * W + gap + r.randint(0, 15)
                cmds = [box([0, 0, 0], [W, W, T])] + cut(first) + [wall(x0, x1, y), box([W + gap, 0, 0], [W, W, T], "join")] + cut([W + gap + x for x in second])
                want = 2 * W * W - 2 * n * 20 * l + (x1 - x0) * H + 2 * (2 * W - 2 * n * l)
            elif kind == "crossing, slots both sides":
                left, right = sorted(r.sample((4, 14, 24), n)), sorted(r.sample((56, 66, 76), 1 + (i // 3) % 3))
                high, low = r.choice([(30, 14), (14, 30), (24, 16)])
                x0, x1 = -r.randint(1, 15), W + r.randint(1, 15)
                cmds = [box([0, 0, 0], [W, W, T])] + cut(left + right) + [wall(x0, x1, y, high), box([43, -10, T], [4, W + 20, low], "join")]
                m = len(left + right)
                want = W * W - m * 20 * l + (x1 - x0) * high + 2 * (W - m * l) + (W + 20) * low + 2 * W
            else:
                x0, x1 = -r.randint(1, 15), r.choice([85, 88, W + 10])
                cmds = [box([0, 0, 0], [W, W, T]), wall(x0, x1, y)] + cut(first, T + 1 + 3)
                want = W * W - n * 20 * l + (x1 - x0) * H - n * l * 3 + 2 * (min(x1, W) - n * l)
            if i % 4:
                axis = [r.randint(-3, 3), r.randint(-3, 3), r.choice([-2, -1, 1, 2])]
                cmds.append(dict(command="solid.move", params=dict(bodies=["P"], axis=axis, angle=r.randint(3, 177), origin=[3, -7, 11])))
            cmds.append(dict(command="surface.midsurface", params=dict(body="P", max_thickness=5, min_aspect=3, body_name="Mid")))
            cmds.append(dict(command="inspect.measure", params={}))
            out.append(dict(kind=kind, want=want, commands=cmds))
    return out


def made(cli, p):
    r = subprocess.run([cli, "run", "-", "--results", "--quiet", "--json-out", "/dev/stdout"], input=json.dumps(dict(commands=p["commands"])), capture_output=True, text=True)
    if r.returncode:
        return dict(refused=r.stderr.strip()[-300:])
    done = json.loads(r.stdout)
    mid = [b for b in done[-1]["bodies"] if b["name"] == "Mid"]
    return dict(area=mid[0]["area_mm2"], warning=done[-2]["warning"] or "", bodies=len(mid))


def main():
    cli, out = sys.argv[1:3]
    all_parts = parts()
    with ThreadPoolExecutor(4) as pool:
        got = list(pool.map(lambda p: made(cli, p), all_parts))
    json.dump([dict(kind=p["kind"], want=p["want"], **g) for p, g in zip(all_parts, got)], open(out, "w"), indent=0)
    base = json.load(open(sys.argv[3])) if len(sys.argv) > 3 else None
    table, newly, wrong = {}, 0, 0
    for i, (p, g) in enumerate(zip(all_parts, got)):
        row = table.setdefault(p["kind"], dict(parts=0, refused=0, right=0, no_value=0, base_refused=0, base_right=0, newly_refused=0))
        row["parts"] += 1
        row["refused"] += "refused" in g
        row["no_value"] += p["want"] is None
        right = lambda x: p["want"] is not None and "area" in x and abs(x["area"] - p["want"]) < 1e-6 * p["want"]
        row["right"] += right(g)
        if base:
            b = base[i]
            row["base_refused"] += "refused" in b
            row["base_right"] += right(b)
            if "refused" in g and "refused" not in b:
                row["newly_refused"] += 1
                newly += 1
                print("NEWLY REFUSED", i, p["kind"], g["refused"], json.dumps(p["commands"]))
            elif "area" in g and p["want"] is not None and not right(g):
                wrong += 1
                print("NOT RIGHT", i, p["kind"], g["area"], "wanted", p["want"], "0.75.0", b.get("area"), g["warning"][:400], json.dumps(p["commands"]))
            elif "area" in g and p["want"] is None and "area" in b and g["area"] < b["area"] - 1e-6:
                print("LESS THAN 0.75.0", i, p["kind"], g["area"], b["area"], json.dumps(p["commands"]))
    for kind, row in table.items():
        print(kind, row)
    print("PARTS", len(all_parts), "NEWLY REFUSED", newly, "NOT RIGHT", wrong)
    sys.exit(bool(newly or wrong))


main()

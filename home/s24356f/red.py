"""Puts the behaviour before this branch's last fixes back, one place each, and checks that each new test fails there. In the repo's root."""
import subprocess, sys
K = "solidcore/crates/solidcore-kernel/src/"
S = "crates/kernel-solidcore/src/surfaces.rs"
back = [
    # an edge is looked at in its 16 stations alone
    (K+"query/foot_lines.rs", "    on.extend(on_parts_between(k, brep, e, face, &near, reach)?);\n", ""),
    # no cut stops in a gap
    ("crates/kernel-solidcore/src/splitface.rs", "Some(Cut::To(run_on)) =>", "Some(Cut::To([a, b])) if a.is_some() || b.is_some() => Some(tool.clone()),\n        Some(Cut::To(run_on)) =>"),
    # a solid among the bodies is refused
    (S, "    if !bodies.iter().all(|b| b.is_surface()) {\n", "    if !bodies.iter().all(|b| b.is_surface()) {\n        return Err(failed(\"stitch: a solid\"));\n    }\n    if !bodies.iter().all(|b| b.is_surface()) {\n"),
    # what runs on past a side is not named by a Stitch
    ("crates/doc/src/eval_surface.rs", "left.runs_past.retain(|r| r.through == [false, true]);", "left.runs_past.clear();"),
]
runs = [
    (["cargo", "test", "-p", "solidcore-ops", "--test", "ops", "--no-fail-fast", "--", "stitch"], "solidcore", ["a_narrow_floor_under_a_long_wall_is_found"]),
    (["cargo", "test", "-p", "solidcraft-engine", "--lib", "--no-fail-fast", "--", "cmd::surface::"], ".",
     ["a_stitch_divides_the_floor_wherever_a_wall_stands_on_it", "a_wall_on_one_leg_of_a_floor_divides_that_leg", "a_leg_with_holes_is_divided_or_left_whole_and_said",
      "a_stitch_that_divides_faces_refuses_nothing_the_plain_one_builds", "a_stitch_of_a_wall_over_a_gap_saved_by_0_73_0_divides_one_leg_when_asked", "a_wall_with_round_corners_past_the_floor_is_joined_and_named"]),
]
# each fix of the last round on its own: the rest as the branch has it
round2 = [
    # a cut may take off a piece beside which nothing stands
    (K+"query/dividing_cut.rs", "        if !taken(*n, *m).into_iter().all(|chord| alone.join(chord)) {", "        if !taken(*n, *m).into_iter().all(|chord| alone.join(chord) || *n < usize::MAX) {"),
]
runs2 = [
    (["cargo", "test", "-p", "solidcore-ops", "--test", "ops", "--no-fail-fast", "--", "stitch"], "solidcore", ["the_one_cut_that_divides_a_floor_along_a_foot_is_told_beforehand"]),
]
bad = []
def one(back, runs):
    try:
        for path, now, was in back:
            with open(path) as f: s = f.read()
            assert s.count(now) == 1, (path, now, s.count(now))
            with open(path, "w") as f: f.write(s.replace(now, was))
        if "--patch-only" in sys.argv: subprocess.run(["git", "diff", "--stat"]); return
        for command, where, names in runs:
            p = subprocess.run(command, cwd=where, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
            lines = p.stdout.splitlines(); print("\n".join(lines[-150:]))
            failed = {l.split()[1].split("::")[-1] for l in lines if l.startswith("test ") and l.endswith("FAILED") and not l.startswith("test result")}
            print("failed there:", sorted(failed))
            bad.extend([n for n in names if n not in failed] + [n+" (unexpected)" for n in failed if n not in names])
    finally:
        subprocess.run(["git", "checkout", "-q", "--"] + sorted({b[0] for b in back}), check=True)
one(back, runs); one(round2, runs2)
print("NOT RED or unexpected:", bad or "none"); sys.exit(bool(bad))

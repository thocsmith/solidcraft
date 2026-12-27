"""red.py: tests that have to fail. This head's new tests with its two checks answering "nothing found": all have to fail in an assertion. Puts the tree back."""
import re, subprocess, sys

HEAD = subprocess.run(["git", "rev-parse", "HEAD"], stdout=subprocess.PIPE, text=True, check=True).stdout.strip()
KERNEL, ENGINE = ["-p", "solidcraft-kernel-solidcore", "--lib"], ["-p", "solidcraft-engine", "--test", "integration"]
EXTEND = "crates/kernel-solidcore/src/surface_extend.rs"


def tests(names, where):
    out = ""
    for w in where:
        r = subprocess.run(["cargo", "test", *w, "--no-fail-fast", "--", *names], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(r.stdout[-12000:], flush=True)
        out += r.stdout
    return {n: (re.findall(rf"^test \S*{n} \.\.\. (\w+)", out, re.M) or ["not run"])[0] for n in names}


def say(title, state, must):
    print(f"== {title}")
    for n, s in state.items():
        print(f"{n}: {s}{' (must fail)' if n in must else ''}")
    return all(state[n] == "FAILED" for n in must)


ok = []
NEW = ["a_tangent_run_off_beside_the_sheets_other_end_never_ends_behind_a_block",
       "a_tangent_or_curvature_extension_never_goes_on_behind_a_block_near_the_sheets_other_end",
       "a_tangent_or_curvature_extension_never_runs_through_a_body"]
try:
    s = open(EXTEND).read()
    for a, b in (("    if crate::surface_trim::runs_behind(out, body, target)? {", "    if crate::surface_trim::runs_behind(out, body, target)? && false {"),
                 ("        if out.face_at(p, tol).is_some() && !ends_on(", "        if false && out.face_at(p, tol).is_some() && !ends_on(")):
        assert s.count(a) == 1, a
        s = s.replace(a, b)
    open(EXTEND, "w").write(s)
    ok.append(say("without the two checks", tests(NEW, [KERNEL]), NEW))
finally:
    subprocess.run(["git", "checkout", "-q", "-f", "HEAD", "--", EXTEND], check=True)
sys.exit(not all(ok))

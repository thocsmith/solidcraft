"""red.py: tests that have to fail. First the earlier head's new tests against the version of the stop they were written
against (94cf5c6b99), both as they were at 26f960a6bc. Then this head's new tests with its two checks answering "nothing found".
The ones in MUST have to fail in an assertion. Puts the tree back."""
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
MUST = ["an_extension_that_spreads_never_goes_on_behind_a_rib", "an_extension_whose_sides_widen_stops_on_the_end_of_a_rib",
        "natural_extends_beside_a_rib_saved_by_0_73_0_rebuild_as_saved"]
TOLD = ["a_hooked_sheet_never_goes_on_behind_a_block_beside_its_other_end", "a_hooked_sheet_run_through_itself_to_a_whole_body_is_refused",
        "a_natural_extension_that_folds_back_is_refused_behind_a_block"]
try:
    subprocess.run(["git", "checkout", "-q", "--detach", "26f960a6bc266abe19fa7fe3ee49335136858a84"], check=True)
    subprocess.run(["git", "checkout", "-q", "94cf5c6b99a3ffdce337375f4284ac5fdedba7a4", "--", "solidcore/crates/solidcore-ops/src/stop.rs"], check=True)
    ok.append(say("the check that accepted more", tests(MUST + TOLD, [KERNEL, ENGINE]), MUST))
finally:
    subprocess.run(["git", "checkout", "-q", "-f", "--detach", HEAD], check=True)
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

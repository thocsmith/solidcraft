"""red.py: the new tests against the version of the stop they were written against (94cf5c6b99): the ones in MUST have to fail
in an assertion. Puts the tree back."""
import re, subprocess, sys

OLD, FILE = "94cf5c6b99a3ffdce337375f4284ac5fdedba7a4", "solidcore/crates/solidcore-ops/src/stop.rs"
MUST = ["an_extension_that_spreads_never_goes_on_behind_a_rib", "an_extension_whose_sides_widen_stops_on_the_end_of_a_rib",
        "natural_extends_beside_a_rib_saved_by_0_73_0_rebuild_as_saved"]
TOLD = ["a_hooked_sheet_never_goes_on_behind_a_block_beside_its_other_end", "a_hooked_sheet_run_through_itself_to_a_whole_body_is_refused",
        "a_natural_extension_that_folds_back_is_refused_behind_a_block"]
names, out = MUST + TOLD, ""
subprocess.run(["git", "checkout", "-q", OLD, "--", FILE], check=True)
try:
    for where in (["-p", "solidcraft-kernel-solidcore", "--lib"], ["-p", "solidcraft-engine", "--test", "integration"]):
        r = subprocess.run(["cargo", "test", *where, "--no-fail-fast", "--", *names], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(r.stdout[-12000:], flush=True)
        out += r.stdout
finally:
    subprocess.run(["git", "checkout", "-q", "HEAD", "--", FILE], check=True)
state = {n: (re.findall(rf"^test \S*{n} \.\.\. (\w+)", out, re.M) or ["not run"])[0] for n in names}
for n, s in state.items():
    print(f"{n}: {s}")
sys.exit(any(state[n] != "FAILED" for n in MUST))

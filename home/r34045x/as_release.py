"""as_release.py OLD NEW CASES...: `verify.py compare` (hand values, results, refusals, times), and also fails where a variant
disagrees with its case with NEW but not with OLD. Where OLD can't build the case itself, a twin it builds stands for it."""
import os, re, subprocess, sys
TWINS = {"varies, then thickened": "the same leaning sheet drawn, then thickened"}
run = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "verify.py"), "compare", *sys.argv[1:]],
                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
print(run.stdout, end="")
found = {}
for line in run.stdout.splitlines():
    m = re.match(r"(?:BAD )?\s*(.+?)~(\w+): .*?variant: (.*?)( \(the old one too\))?(?: \|\| .*)?$", line)
    if m: found[m[1], m[2]] = (m[3], bool(m[4]))
new = {k: v for k, v in found.items() if not v[1]}
for (case, kind), (what, _) in sorted(new.items()):
    twin = found.get((TWINS.get(case), kind))
    if twin and twin == (what, True): del new[case, kind]; print(f"as its twin, which the release has too: {case}~{kind}: {what}")
said = re.search(r"variant disagrees (\d+)", run.stdout)
if int(said[1]) != len(found) if said else not run.returncode: print("the variants were not all read"); sys.exit(1)
for (case, kind), (what, _) in sorted(new.items()): print(f"NOT IN THE RELEASE: {case}~{kind}: {what}")
print(f"variants that disagree: {len(found)}, not in the release: {len(new)}")
sys.exit(1 if run.returncode or new else 0)

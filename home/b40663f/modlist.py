"""Merges upstream/main. The only conflict it solves is two `mod` lines added at one place of the engine's test list: both stay, sorted."""
import re, subprocess, sys

FILE = "crates/engine/src/tests.rs"
git = lambda *a: subprocess.run(["git", "-c", "user.name=x", "-c", "user.email=x@example.invalid", *a], text=True, capture_output=True)
if git("merge", "--no-edit", "upstream/main").returncode:
    left = git("diff", "--name-only", "--diff-filter=U").stdout.split()
    if left != [FILE]:
        sys.exit(f"other conflicts: {left}")

    def both(hunk):
        lines = [l for l in hunk[0].splitlines() if not re.match(r"[<|=>]{7}", l)]
        if not all(re.fullmatch(r"mod \w+;", l) for l in lines):
            sys.exit(f"not a list of modules: {lines}")
        return "".join(l + "\n" for l in sorted(set(lines)))

    text = re.sub(r"<{7} .*?\n>{7} [^\n]*\n", both, open(FILE).read(), flags=re.S)
    open(FILE, "w").write(text)
    git("add", FILE)
    done = git("commit", "--no-edit")
    if done.returncode:
        sys.exit(done.stdout + done.stderr)
print(git("log", "-1", "--stat", "--format=%h %s", "--", FILE).stdout, git("status", "--short", "--untracked-files=no").stdout)
print(git("diff", "HEAD^1", "HEAD", "--", FILE).stdout[:3000])

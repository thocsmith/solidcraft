"""rows.py LIST: runs a branch's own checks in the current folder, one after another.

A row is `name|root or sc|command`. A failing gate-* row stops the list; any other failure is noted and the list goes on.
A row that needs a file the runner doesn't have is named as not run."""
import os, re, shlex, subprocess, sys, time

summary = open(os.environ.get("GITHUB_STEP_SUMMARY", os.devnull), "a")
summary.write("| check | result | seconds |\n|---|---|---|\n")
failed, stop, slow = [], None, float(os.environ.get("LIST_MINUTES", "320")) * 60
begun = time.time()
for line in open(sys.argv[1]):
    line = line.rstrip("\n")
    if not line.strip() or line.startswith("#"):
        continue
    name, where, command = line.split("|", 2)
    want_failure = "MUST-FAIL" in name
    began, result = time.time(), None
    missing = [w for w in re.findall(r"~/[\w./-]+", command) if not os.path.exists(os.path.expanduser(w))]
    if command.startswith("git checkout"):
        continue
    if stop:
        result = f"not run: {stop} failed"
    elif missing or "/home/" in command:
        result = "not run: needs a file of my own machine"
    elif time.time() - begun > slow:
        result = "not run: out of time"
    if result is None:
        print(f"::group::{name}: {command}", flush=True)
        tail = []
        run = subprocess.Popen(["bash", "-c", command], cwd="solidcore" if where in ("sc", "solidcore") else ".",
                               stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        for text in run.stdout:
            sys.stdout.write(text)
            tail = (tail + [text.rstrip()])[-400:]
        code = run.wait()
        print("::endgroup::", flush=True)
        bad = (code == 0) if want_failure else (code != 0)
        ran = [t for t in tail if t.startswith("test result:")]
        count = sum(int(re.search(r"(\d+) passed", t).group(1)) for t in ran)
        result = f"exit {code}" + (f", {count} passed" if ran else "")
        if ran and not count and " test " in command:
            bad, result = True, result + ": no test matched"
        if bad:
            failed.append(name)
            result = "FAILED " + result
            keep = [t for t in tail if re.search(r"^error|^test .*FAILED|panicked at|^\s+--> |^warning: unused", t)]
            for t in (keep[:60] or tail[-30:]):
                print("  " + t)
            if name.startswith("gate"):
                stop = name
    took = int(time.time() - began)
    print(f"ROW {name}: {result} [{took} s]", flush=True)
    summary.write(f"| {name} | {result} | {took} |\n")
summary.close()
print("FAILED:", ", ".join(failed) if failed else "none")
sys.exit(bool(failed))

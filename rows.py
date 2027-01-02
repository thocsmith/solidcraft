"""rows.py LIST N: runs row N of a branch's own checks in the current folder; `rows.py end` names the failed ones and those not run; either makes the job red.

A row is `name|root or sc|command`. A failing gate-* row stops the list; any other failure is noted and the list goes on.
A row that needs a file the runner doesn't have is named as not run."""
import json, os, re, shutil, subprocess, sys, time

STATE = os.path.expanduser("~/rows-state.json")


def free_gb():
    return shutil.disk_usage(".").free // 2**30


state = json.load(open(STATE)) if os.path.exists(STATE) else {"failed": [], "stop": None, "begun": time.time()}
if sys.argv[1] == "end":
    print("FAILED:", ", ".join(state["failed"]) or "none")
    left = state.get("left", [])
    print("NOT RUN:", ", ".join(left) or "none")
    sys.exit(bool(state["failed"] or left))
summary = open(os.environ.get("GITHUB_STEP_SUMMARY", os.devnull), "a")
failed, stop, slow = state["failed"], state["stop"], float(os.environ.get("LIST_MINUTES", "320")) * 60
begun, bad = state["begun"], False
rows = [r.rstrip("\n") for r in open(sys.argv[1]) if r.strip() and not r.startswith("#")]
for line in rows[int(sys.argv[2]):int(sys.argv[2]) + 1]:
    name, where, command = line.split("|", 2)
    want_failure = "MUST-FAIL" in name
    began, result = time.time(), None
    missing = [w for w in re.findall(r"~/[\w./-]+", command) if not os.path.exists(os.path.expanduser(w))]
    if command.startswith("git checkout"):
        continue
    if stop:
        result = f"not run: {stop} failed"
    elif missing or "/home/" in command:
        result = "SKIPPED, NOT TESTED: needs " + " ".join(missing or ["a file of my own machine"])
    elif time.time() - begun > slow:
        result = "not run: out of time"
    if result is not None:
        state.setdefault("left", []).append(name)
    else:
        if free_gb() < 14:  # a full disk ends the runner and loses the log: drop the other workspace's build
            other = "target" if where in ("sc", "solidcore") else "solidcore/target"
            print(f"{free_gb()} GB free: removing {other}", flush=True)
            shutil.rmtree(other, ignore_errors=True)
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
        lost = sum(int(re.search(r"(\d+) failed", t).group(1)) for t in ran)
        if want_failure and not bad and not lost:  # no test ran and failed: a compile error, or none matched
            bad, result = True, result + ": no test failed"
        elif want_failure and not bad:
            result += f", {lost} failed as they must"
        elif ran and not count and " test " in command:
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
    print(f"ROW {name}: {result} [{took} s, {free_gb()} GB free]", flush=True)
    summary.write(f"| {name} | {result} | {took} |\n")
summary.close()
json.dump({"failed": failed, "stop": stop, "begun": begun, "left": state.get("left", [])}, open(STATE, "w"))
sys.exit(bool(bad))

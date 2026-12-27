"""mustfail.py REGEX COMMAND...: passes where COMMAND, a cargo test, was built and failed with output that REGEX matches.
Its lines are indented, so that the list's count of passed tests does not read them."""
import re, subprocess, sys
want, command = sys.argv[1], sys.argv[2:]
out = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
print("\n".join("  | " + l for l in out.stdout.splitlines()[-120:]))
ran = re.search(r"^test result: FAILED\. \d+ passed; (\d+) failed", out.stdout, re.M)
said = re.search(want, out.stdout)
print("MUSTFAIL", "built and ran" if ran else "NOT RUN", "| failed" if out.returncode else "| PASSED", "| as expected: " + said.group(0)[:200] if said else "| NOT for " + want)
sys.exit(0 if ran and out.returncode and said else 1)

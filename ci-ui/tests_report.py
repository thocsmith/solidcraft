#!/usr/bin/env python3
"""tests_report.py JUNIT KNOWN EXIT: name the failed tests of a nextest run and grade them.

A test listed in tests/KNOWN_FAILING_TESTS may fail. Anything else that failed ends the job red."""
import os
import sys
import xml.etree.ElementTree as ET

junit, known_file, status = sys.argv[1], sys.argv[2], int(sys.argv[3])
if status not in (0, 100) or not os.path.exists(junit):
    sys.exit(f"::error::nextest itself failed (exit {status})")
known = {line.split()[0] for line in open(known_file, encoding="utf-8") if line.strip() and not line.startswith("#")}
ran, bad, slow = 0, [], []
for suite in ET.parse(junit).getroot().iter("testsuite"):
    for case in suite.iter("testcase"):
        ran += 1
        name = f"{suite.get('name')}::{case.get('name')}"
        slow.append((float(case.get("time") or 0), name))
        for f in [*case.findall("failure"), *case.findall("error")]:
            if name not in known:
                bad.append((name, (f.get("message") or f.text or "").strip().splitlines()[:3]))
lines = [f"### {os.environ.get('GITHUB_JOB')} {os.environ.get('SHARD', '')}: {ran} tests ran, {len(bad)} failed"]
for name, why in bad:
    print(f"::error title=Test failed::{name}: {' '.join(why)[:600]}")
    lines.append(f"- `{name}`: {' '.join(why)[:300]}")
print("\n".join(lines))
print("slowest: " + ", ".join(f"{n} {t:.0f} s" for t, n in sorted(slow, reverse=True)[:8]))
if os.environ.get("GITHUB_STEP_SUMMARY"):
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
sys.exit(1 if bad else 0)

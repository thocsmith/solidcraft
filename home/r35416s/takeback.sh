#!/bin/bash
# takeback.sh: takes the fix back (every strip whose probes lie on the body is refused, as before) in the working tree.
F=crates/kernel-solidcore/src/surface_extend.rs
python3 -I - $F <<'P'
import re, sys
p = sys.argv[1]; s = open(p).read()
s, n = re.subn(r"if on_the_body && crate::surface_ruled::copies_a_face\([^\n]*\)\? \{", "let _ = (&length, clear);\n    if on_the_body {", s)
assert n == 1, n
open(p, "w").write(s)
P

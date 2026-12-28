"""without.py WHAT: takes one part of the fix out."""
import sys
path = "solidcore/crates/solidcore-kernel/src/surface/mid_joint.rs"
s = open(path).read()
a, b = {
    "closing": ("    if !parted {\n        return Ok(slits_only);", "    if !parted || !loops.is_empty() {\n        return Ok(slits_only);"),
    "sewing": ("                    if pieces > 1 && best", "                    if pieces > 1000 && best"),
}[sys.argv[1]]
assert s.count(a) == 1, s.count(a)
open(path, "w").write(s.replace(a, b))

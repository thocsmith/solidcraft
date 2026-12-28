"""without.py WHAT: takes one part of the fix out and prints the file."""
import sys
K = "solidcore/crates/solidcore-kernel/src/surface/mid_joint.rs"
D = "crates/doc/src/midsurface.rs"
path, a, b = {
    "closing": (K, "    if !parted {\n        return Ok(slits_only);", "    if !parted || !loops.is_empty() {\n        return Ok(slits_only);"),
    "sewing": (K, "                if pieces.len() > 1 {\n                    taken", "                if pieces.len() > 1000 {\n                    taken"),
    "secondpair": (K, "                if pieces.len() > 1 {\n                    taken", "                if pieces.len() > 1 && taken.is_empty() {\n                    taken"),
    "numbers": (D, "Sew::InOrder if differs =>", "Sew::InOrder if differs && sheets.is_empty() =>"),
}[sys.argv[1]]
s = open(path).read()
assert s.count(a) == 1, s.count(a)
open(path, "w").write(s.replace(a, b))

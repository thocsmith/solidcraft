#!/bin/bash
# The new test must fail where the end's check does not ask the question the cuts ask.
set -e
f=crates/kernel-solidcore/src/surface_extend.rs
t=legs_past_the_border_of_a_spline_wall_as_wide_as_one_of_them_end_on_its_surface
cp $f /tmp/keep.rs
python3 - <<'P'
import re
f='crates/kernel-solidcore/src/surface_extend.rs'
s=open(f).read()
a='ToolSide::of_apart(&SplitTool::Face { body: self.target, face }, self.near, self.apart)'
assert s.count(a)==1
s=s.replace(a,'ToolSide::of_apart(&SplitTool::Face { body: self.target, face }, self.near, &FarPoints { near: self.apart.near.clone(), far: Vec::new() })')
open(f,'w').write(s)
P
out=$(cargo test -p solidcraft-kernel-solidcore --lib -- $t 2>&1) && code=0 || code=$?
cp /tmp/keep.rs $f; git diff --quiet
echo "$out" | tail -30
[ $code -ne 0 ] && echo "$out" | grep -q "^test .*$t \.\.\. FAILED"

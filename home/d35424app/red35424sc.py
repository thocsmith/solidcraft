"""Takes fixes of #35424 out of solidcore and the app's kernel, each found exactly once. `wall`: the closed wall's
error and the near sections. `turn`: turned sections compared where they lie in space, and a closed solid's unmatched."""
import sys
K="solidcore/crates/solidcore-kernel/src/"
C=K+"primitive/primitive_creation/p3/construct.rs"
R={"wall":[(C,"if closed || e.is_unported_or_cancelled()","if e.is_unported_or_cancelled()"),
(K+"sweep/skin_closed.rs","            SweepFailure::LoftClosedSectionsTooNear,","            SweepFailure::LoftClosedWeights,")],
"turn":[(C,"let comparison = if let Some([(before, from), (after, to)]) = planes {","let comparison = if let Some([(before, from), (after, to)]) = planes.filter(|_| false) {"),
("crates/kernel-solidcore/src/smlib_sweeps.rs","loft_with_ends_noted(curves, true, ends, false, true)","loft_with_ends_noted(curves, true, ends, false, false)")]}
bad=0
for f,a,b in R[sys.argv[1]]:
    s=open(f).read(); n=s.count(a); print(f,n)
    if n!=1: bad=1; continue
    open(f,"w").write(s.replace(a,b))
sys.exit(bad)

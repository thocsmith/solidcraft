"""Takes the fixes of #35424's last two commits out of the app's crates (exactly one place each)."""
import sys
R=[("crates/kernel-solidcore/src/surfaces.rs","(Some(from), None) if from < sections.len() => from,","(Some(from), None) if from > sections.len() => from,"),
("crates/engine/src/cmd/features.rs","if old.is_some_and(|old| super::edit::stays_closed","if old.is_none() && old.is_some_and(|old| super::edit::stays_closed"),
("crates/doc/src/eval_loft_shape.rs","if *closed && sections.iter().any(|s| s.body.is_some()","if sections.is_empty() && *closed && sections.iter().any(|s| s.body.is_some()")]
root=sys.argv[1] if len(sys.argv)>1 else "."
bad=0
for f,a,b in R:
    s=open(f"{root}/{f}").read(); n=s.count(a); print(f,n)
    if n!=1: bad=1; continue
    open(f"{root}/{f}","w").write(s.replace(a,b))
sys.exit(bad)

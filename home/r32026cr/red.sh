#!/bin/bash
# The fixes are taken back; their tests must all fail. The files are put back after.
old=4da2bf380e526e38338e5ddfe2d0237ee5da6dbd; g=solidcore/crates/cad-geom/src/space_section.rs; ok=1
git checkout -q $old -- $g; touch $g
(cd solidcore; cargo test -p cad-geom --lib -- the_loops_inside_a_bent_outline) > ~/red1.out 2>&1
git checkout -q HEAD -- $g; touch $g
python3 -I - <<'P'
def back(path, was, now):
    text = open(path).read()
    assert text.count(was) == 1, (path, was)
    open(path, "w").write(text.replace(was, now))
back("crates/kernel-solidcore/src/surfaces.rs", "e if crate::body::ops_stopped(&e) => crate::body::ops_failure(\"surface loft\", e),", "e if false => crate::body::ops_failure(\"surface loft\", e),")
back("crates/kernel-solidcore/src/loft_space_solid.rs", "gap.is_some_and(|gap| gap <= within)", "gap.is_none_or(|gap| gap <= within || gap < 1.0)")
back("crates/doc/src/eval_loft_space.rs", "if !holes.is_empty() {", "if holes.len() > 1000 {")
P
[ $? = 0 ] || { git checkout -q -- crates; echo "a line to take back is not there"; exit 1; }
cargo test -p solidcraft-kernel-solidcore --lib -- a_loft_stopped_at_any_step a_curved_end_is_proved > ~/red2.out 2>&1
cargo test -p solidcraft-engine --test integration -- a_loft_is_refused_when_an_edit_bends a_profile_of_the_same_sketch_does_not_hide > ~/red3.out 2>&1
git checkout -q -- crates
for k in 1:1 2:2 3:2; do o=~/red${k%:*}.out; grep -E "^test |panicked|^error|test result" $o; n=$(grep -c "^test .*::.*FAILED" $o)
  echo "${k%:*}: $n of ${k#*:} fail without the fixes"; [ "$n" = "${k#*:}" ] || ok=0; done
[ $ok = 1 ]

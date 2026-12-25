#!/bin/bash
# The three fixes are taken back, one line each; their tests must all fail. The files are put back after.
python3 -I - <<'P'
def back(path, was, now):
    text = open(path).read()
    assert text.count(was) == 1, (path, was)
    open(path, "w").write(text.replace(was, now))
d = "crates/kernel-solidcore/src/"
back(d + "validity.rs", "solidcore_ops::Body::first_sheet_crossing)?.is_some()", "solidcore_ops::Body::first_crossing)?.is_some()")
back(d + "surfaces.rs", ".filter(|_| flat)", ".filter(|_| flat && false)")
back(d + "surfaces.rs", "crate::build::closed_loft_reversed(&mut loops, ring && loft_shape::makes_ring(rails, shape))?", "crate::build::closed_loft_reversed(&mut loops, true)?")
P
[ $? = 0 ] || { git checkout -q -- crates; echo "a line to take back is not there"; exit 1; }
cargo test -p solidcraft-kernel-solidcore --lib -- a_sheet_loft_between_bent_loops_whose_band_crosses a_sheet_loft_between_nearly_flat_loops a_loft_between_sections_in_one_plane_shows > ~/red.out 2>&1
git checkout -q -- crates
grep -E "^test |panicked|^error|test result" ~/red.out
n=$(grep -c "^test loft.*FAILED" ~/red.out)
echo "$n of the 3 tests fail without the fixes"; [ "$n" = 3 ]

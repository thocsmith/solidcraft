#!/bin/bash
# Is the stitch of two planes on each other beside a dome refused again without #41128's change?
# Both rounds must also pass the test of both ways apart. Restores the two files.
T=crates/kernel-solidcore/src/surface_offset_definition_tests.rs
P=solidcore/crates/solidcore-kernel/src/topology/brep/p9.rs
cat >> $T <<'R'

#[test]
fn zz_stitch_of_all() {
    let block = crate::box_solid(Vec3::ZERO, Vec3::new(100.0, 60.0, 4.0)).unwrap();
    let planes = crate::copy_faces(&block, &[Vec3::new(50.0, 30.0, 4.0), Vec3::new(50.0, 30.0, 0.0)]).unwrap();
    let far = crate::transform_matrix(&dome(), [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [200., 0., 0., 1.]]).unwrap();
    let base = crate::surfaces::stitch(&[&planes, &far], 0.01).unwrap();
    let all = crate::surfaces::offset_faces_as_stitched(&base, &[0, 1, 2], -2.0, 0.01);
    println!("STITCH {}", all.map_or_else(|e| format!("refused: {e}"), |b| format!("made: {} faces, {} shells", b.face_count(), b.shell_count())));
}
R
round() {
  cargo test -p solidcraft-kernel-solidcore --lib -- --nocapture --test-threads 1 zz_stitch_of_all faces_offset_onto_each_other > ~/cause-$1.log 2>&1; r=$?
  echo "$1: exit $r; $(grep -o 'STITCH .*' ~/cause-$1.log); $(grep 'test result' ~/cause-$1.log)"; [ $r = 0 ] || tail -40 ~/cause-$1.log
  return $r
}
round with; a=$?
python3 - $P <<'R'
import re, sys
s = open(sys.argv[1]).read()
s, n = re.subn(r"return region_by_clear_rays\(k, query, b, &edges, &parameters, ray_start\)\?\s*\.map\(Some\)\s*\.ok_or_else\(\|\| failure\(TopologyFailure::RayFoundNoRegion\)\);", "return Err(failure(TopologyFailure::RayFoundNoRegion));", s)
assert n == 1, n
open(sys.argv[1], "w").write(s)
R
b=$?; [ $b != 0 ] || { round without; b=$?; }
git checkout -q -- $T $P
if [ $a = 0 ] && [ $b = 0 ] && grep -q 'STITCH made' ~/cause-with.log && grep -q 'STITCH refused' ~/cause-without.log; then echo "cause shown: made with it, refused without it"; else echo "cause NOT shown"; exit 1; fi

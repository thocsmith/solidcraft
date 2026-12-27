#!/bin/bash
# Each fix taken back alone: its test must fail. One small test build (kernel-solidcore's) per round.
# The tests are in surface_offset::definition_tests. First all five must run and pass with the fixes in.
ok=1; K=crates/kernel-solidcore/src; M=surface_offset::definition_tests::
run() { cargo test -p solidcraft-kernel-solidcore --lib -- "$@" > ~/red.out 2>&1; }
t1=${M}a_kept_offset_that_ends_inside_a_block_cuts_as_its_net_does
t2=${M}a_kept_offset_counts_as_its_net
t3=${M}a_kept_offset_of_a_torus_is_a_torus
t4=${M}a_kept_offsets_seam_gives_way_to_its_rims
t5=${M}the_offset_halves_of_a_turned_face_are_one_surface
run --exact $t1 $t2 $t3 $t4 $t5; grep -E "^test |^error" ~/red.out
n=$(grep -cE "^test .* \.\.\. ok$" ~/red.out); echo "with every fix in: $n of 5 pass"
[ "$n" = 5 ] || { tail -40 ~/red.out; exit 1; }
back() { # name, file, sed edit, test
  local s=$(date +%s)
  sed -i "$3" "$2"
  if [ "$(git diff --numstat -- "$2" | cut -f1,2 | tr '\t' ' ')" != "1 1" ]; then echo "$1: the edit doesn't change one line of $2"; ok=0; git checkout -q -- "$2"; return; fi
  run --exact "$4"
  if grep -qE "^test $4 \.\.\. FAILED" ~/red.out; then echo "$1: ${4##*::} fails without the fix, as it must"
  elif grep -qE "^test $4 \.\.\. ok" ~/red.out; then echo "$1: ${4##*::} PASSES without the fix"; ok=0
  elif grep -qE "^error(\[|:)" ~/red.out; then echo "$1: does not compile without the fix"; ok=0
  else echo "$1: the test did not run"; ok=0; fi
  grep -E "^error(\[|:)|panicked at" -A3 ~/red.out | head -12
  git checkout -q -- "$2"; touch "$2"; echo "($1: $(($(date +%s) - s)) s)"
}
back tool $K/splitface.rs 's/held_by_definition(f.modelled())/held_by_definition(\&f.surface)/' $t1
back label $K/surface_kind.rs 's/.map(Face::modelled)/.map(|f| \&f.surface)/' $t2
back flat $K/body.rs 's/match face.modelled() {/match \&face.surface {/' $t2
back "seam pick" $K/smooth_edges.rs 's/runs_down(face.modelled(),/runs_down(\&face.surface,/' $t4
back halves $K/offset.rs 's/(a.kept_offset(a_form), c.kept_offset(c_form))/(a.kept_offset(None), c.kept_offset(None))/' $t5
back seam $K/topo.rs 's/((&x.surface, x.nurbs.as_ref()), (&y.surface, y.nurbs.as_ref()))/((\&x.surface, None), (\&y.surface, None))/' $t5
# last: it builds solidcore-ops again, and what is on it
back torus solidcore/crates/solidcore-ops/src/face_surface.rs 's/let held = f.modelled();/let held = \&f.surface;/' $t3
[ $ok = 1 ] && echo "7 of 7 fail without their fix"
[ $ok = 1 ]

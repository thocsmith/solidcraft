#!/bin/bash
# Each fix taken back alone: its test must fail. Run from the workspace's root.
ok=1; K=crates/kernel-solidcore/src
back() { # name, folder, "file;sed" lines, tests that must fail, cargo test arguments
  local name=$1 dir=$2 edits=$3 tests=$4 f e t; shift 4
  while IFS=';' read -r f e; do
    sed -i "$e" "$f"; git diff --quiet -- "$f" && { echo "$name: the line to take back in $f is not there"; ok=0; }
  done <<< "$edits"
  (cd "$dir"; cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error" ~/red.out
  for t in $tests; do
    grep -qE "^test .*$t.* FAILED" ~/red.out && echo "$name: $t fails without the fix, as it must" || { echo "$name: $t NOT red"; ok=0; }
  done
  git checkout -q -- crates solidcore; while IFS=';' read -r f e; do touch "$f"; done <<< "$edits"
}
T="$K/splitface.rs;s/held_by_definition(f.modelled())/held_by_definition(\&f.surface)/"
L="$K/surface_kind.rs;s/.map(Face::modelled)/.map(|f| \&f.surface)/"
O="$K/surface_kind.rs;s/match f.modelled() {/match \&f.surface {/"
P="$K/body.rs;s/match face.modelled() {/match \&face.surface {/"
S="$K/offset.rs;s/one_turned_surface(a.modelled(), c.modelled(),/one_turned_surface(\&a.surface, \&c.surface,/"
R="$K/topo.rs;s/one_turned_surface(x.modelled(), y.modelled(),/one_turned_surface(\&x.surface, \&y.surface,/"
k="-p solidcraft-kernel-solidcore --lib -- offset_definition"
back tool . "$T" a_kept_offset_that_ends_inside_a_block $k
back label . "$L" a_kept_offset_counts_as_its_net $k
back flat . "$P" a_kept_offset_counts_as_its_net $k
back halves . "$S" the_offset_halves_of_a_turned_face $k
back seam . "$R" the_offset_halves_of_a_turned_face $k
back stretch solidcore "solidcore/crates/cad-geom/src/affine.rs;s/if whole \&\& largest == 1.0/if (largest - 1.0).abs() < 1e-9/" a_map_that_is_nearly_rigid -p cad-geom --lib -- affine
back hole . "crates/feature-holes/src/entry_rise_body.rs;s/rec.modelled()/\&rec.surface/" the_entry_rise_on_a_kept_offset -p solidcraft-feature-holes --lib -- entry_rise
back app . "$T
$O
crates/doc/src/project3d.rs;s/ \&\& !alone(f)//
crates/doc/src/model_cache.rs;s/filter(|\&(f, _)| !keeps(f))/filter(|_| true)/" "a_new_offset_cuts_and_is_crossed a_new_offset_is_named_by_its_net cuts_and_crossings_0_73_0_saved a_saved_fitted_mark_on_a_kept cuts_through_two_faces_0_73_0_saved" -p solidcraft-engine --lib -- offset_definition_saved
back "half curve said" . "crates/doc/src/project.rs;s/warn.extend(offset_face_alone_warning(.*$//" cuts_and_crossings_0_73_0_saved -p solidcraft-engine --lib -- offset_definition_saved
back crossing . "$L" a_new_offset_cuts_and_is_crossed -p solidcraft-engine --lib -- offset_definition_saved
[ $ok = 1 ]

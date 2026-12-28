#!/bin/bash
# red.sh WHICH...: each fix taken back alone; its own test must fail, for its own reason.
ok=1
back() { # name, file, perl, folder, words the failure must hold, test, cargo arguments
  n=$1; f=$2; perl -0pi -e "$3" $f; git diff --quiet && { echo "$n: the line to take back is not there"; ok=0; return; }
  git diff | grep '^[-+]' | cut -c1-200
  (cd $4 && cargo test "${@:7}" -- $6) > ~/red-$n.out 2>&1; grep -E "^test |^error|panicked" -A3 ~/red-$n.out | cut -c1-400 | head -30
  if grep -q "^test .*$6.*FAILED" ~/red-$n.out && grep -qF -- "$5" ~/red-$n.out; then echo "$n: fails without the fix, as it must"; else echo "$n: NOT red"; tail -30 ~/red-$n.out | cut -c1-400; ok=0; fi
  git checkout -q -- $f; touch $f
}
K=solidcore/crates/solidcore-kernel/src/eval/own_surface.rs; O=solidcore/crates/solidcore-ops/src/surface_cvs/own_surface.rs; D=crates/engine/src/cmd/edit.rs; H=crates/engine/src/cmd/surface.rs; J=crates/engine/src/schema/surface.rs
T=an_edit_keeps_the_shrinking_however_the_command_is_written; W=match_surface_refuses_the_solid_a_split_wall_is_on_and_the_help_says_so
for w in "$@"; do case $w in
  reaches) back reaches $K 's/\.filter\(\|&k\| allowed\(k\)\)/.filter(|&k| k.is_finite() || allowed(k))/' solidcore "left: [[0.0, 0.5], [0.5, 0.5]]" a_parameter_line_reaches_its_face_s_end_beside_a_knot -p solidcore-kernel --lib;;
  stop) back stop $O 's/(    \/\/ refusal, of a call that was stopped\n)    not_cancelled\(\)\?;\n/$1/' solidcore "a_parameter_line_stopped_while_it_is_made_is_a_cancel" a_parameter_line_stopped_while_it_is_made_is_a_cancel -p solidcore-ops --lib;;
  trim) back trim $D 's/\*shrink_surface && spec\.id == "surface\.trim"/*shrink_surface \&\& cid == "surface.trim"/' . "Surface.Trim: the face lost its own surface" $T -p solidcraft-engine --lib;;
  extend) back extend $D 's/\*shrink_surface && spec\.id == "surface\.extend"/*shrink_surface \&\& cid == "surface.extend"/' . "Surface.Extend: the face lost its own surface" $T -p solidcraft-engine --lib;;
  split) back split $D 's/\*shrink_surface && spec\.id == "solid\.split_face"/*shrink_surface \&\& cid == "solid.split_face"/' . "Solid.Split_Face: the face lost its own surface" $T -p solidcraft-engine --lib;;
  help) back help $H 's/surface\.match works on a whole surface body: it refuses a solid, and of a sheet it leaves only the matched face; a cut/a cut/g' . "surface.trim: " $W -p solidcraft-engine --lib;;
  schema) back schema $J 's/body: it refuses a solid, and of a sheet it leaves only the matched face\. A cut face with/body. A cut face with/g' . "surface.trim: " $W -p solidcraft-engine --lib;;
esac; done
[ $ok = 1 ]

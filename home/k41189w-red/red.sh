#!/bin/bash
# Each part of this round taken back alone: its test must fail.
ok=1
back() { # name, folder to test in, file, sed, cargo test arguments
  sed -i "$4" "$3"; git diff --quiet && { echo "$1: the line to take back is not there"; ok=0; return; }
  (cd "$2" && shift 4 && cargo test "$@") > ~/red.out 2>&1; grep -E "^test |^error|panicked|Made \{" ~/red.out
  grep -q "^test .*FAILED" ~/red.out && echo "$1: fails without it, as it must" || { echo "$1: NOT red"; ok=0; }
  git checkout -q -- crates solidcore; touch "$3"
}
a=crates/doc/src/midsurface/steps/at_level.rs; s=crates/doc/src/midsurface/steps.rs; e=crates/engine/src/cmd/surface.rs
all() { grep -cE "^test .* \.\.\. FAILED" ~/red.out | grep -qx "$2" || { echo "$1: not all $2 red"; ok=0; }; }
back openings . $a 's/let why = self.openings(&mut out, level)?;/let why = None;/' -p solidcraft-engine --test integration --no-fail-fast -- a_slanted_bore_is_cut a_tapered_hole_is a_slot_with_leaning
all openings 3
back outline . $a 's/if curved.is_empty() {/if curved.len() < usize::MAX {/' -p solidcraft-engine --test integration --no-fail-fast -- a_disc_with_a_leaning_side
back search . $e 's/MidsurfaceSteps::OneLevel => mid::StepMode::Level(None)/MidsurfaceSteps::OneLevel => mid::StepMode::Apart/' -p solidcraft-engine --test integration --no-fail-fast -- the_analysis_reaches
back pad . $s 's/feet\.iter()\.map(move/feet.iter().take(0).map(move/' -p solidcraft-engine --test integration --no-fail-fast -- a_slanted_bore_is_cut
back triangles . $s 's/ && (there || !in_one_plane(q, x, \[f, g\], slack))//' -p solidcraft-engine --test integration --no-fail-fast -- a_leaning_step_in_triangles a_side_in_triangles
all triangles 2
[ $ok = 1 ]

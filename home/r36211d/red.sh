#!/bin/bash
# The behaviour alone is taken back (the way on is never named; a reversed face that is trimmed is only called
# reversed): both new tests must fail by their own assertions. The file is put back after.
f=crates/doc/src/eval_edit_face.rs
python3 -I - <<'P' || exit 1
f = "crates/doc/src/eval_edit_face.rs"
s = open(f).read()
for was, now in [("        if net.trimmed {\n", "        if net.trimmed && false {\n"),
                 ("    mb.body.is_surface() && mb.body.face_count() == 1 &&", "    false && mb.body.is_surface() && mb.body.face_count() == 1 &&")]:
    assert s.count(was) == 1, was
    s = s.replace(was, now)
open(f, "w").write(s)
P
cargo test -p solidcraft-engine --lib -- names_a_way_on_that_works says_what_an_earlier_feature_did > ~/red.out 2>&1
git checkout -q HEAD -- $f
grep -E "^test |panicked|^error|test result" ~/red.out
grep -A3 panicked ~/red.out | cut -c1-600
n=$(grep -c "^test .*FAILED" ~/red.out)
echo "$n of the 2 new tests fail without the change"
[ "$n" = 2 ]

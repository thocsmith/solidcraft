#!/bin/bash
# 1. The farthest distance without the places by the body's border: its test must fail.
# 2. The saved design as after a release: with this change's result number alone it is made again, without it the
#    old answer stays without a word (its test must fail). The files are put back after.
f=crates/kernel-solidcore/src/surface_extend.rs; p=crates/kernel/src/result_versions/pending; mine=$p/offset-extend-ends-past-a-body.txt; ok=1
grep -q "farthest = past.iter().chain(&between)" $f || { echo "the line to take back is not there"; exit 1; }
sed -i 's/farthest = past.iter().chain(&between)/farthest = past.iter().chain(if past.is_empty() { \&between[..] } else { \&[] })/' $f
cargo test -p solidcraft-kernel-solidcore --lib -- an_end_that_leaves_the_body > ~/red.out 2>&1
git checkout -q -- crates; grep -E "^test |panicked|^error|test result" ~/red.out
grep -q "^test .*FAILED" ~/red.out && echo "1: fails without the fix, as it must" || ok=0
saved() { cargo test -p solidcraft-engine --lib -- extensions_past_a_body_saved_by_0_72_0 > ~/red.out 2>&1; grep -E "^test |panicked|^error|test result" ~/red.out; }
find $p -name '*.txt' ! -path $mine -delete; touch crates/kernel/build.rs; saved
grep -q "^test .*ok$" ~/red.out && echo "2: made again by this number alone" || ok=0
rm $mine; touch crates/kernel/build.rs; saved
grep -q "^test .*FAILED" ~/red.out && echo "2: without it the saved result stays, as expected" || ok=0
git checkout -q -- crates; touch crates/kernel/build.rs $f; [ $ok = 1 ]

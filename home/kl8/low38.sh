#!/bin/bash
# low38.sh SHA: both all-target checks of that commit and its kernel tests of extensions and trims, then the tree is put back.
h=$(git rev-parse HEAD); git checkout -q --detach "$1" || exit 1; git log -1 --oneline; r=0
cargo check --workspace --all-targets --keep-going --message-format short || r=1
(cd solidcore && cargo check --workspace --all-targets --keep-going --message-format short) || r=1
cargo test -p solidcraft-kernel-solidcore --lib --no-fail-fast -- surface_extend surface_trim || r=1
cargo fmt --all --check || r=1
git checkout -q -- . ; git checkout -q --detach $h || exit 1; exit $r

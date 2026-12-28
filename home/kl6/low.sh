#!/bin/bash
# low.sh SHA: both all-target checks of that commit, then the tree is put back.
h=$(git rev-parse HEAD); git checkout -q --detach "$1" || exit 1; git log -1 --oneline; r=0
cargo check --workspace --all-targets --keep-going --message-format short || r=1
(cd solidcore && cargo check --workspace --all-targets --keep-going --message-format short) || r=1
git checkout -q -- . ; git checkout -q --detach $h || exit 1; exit $r

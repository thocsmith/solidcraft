#!/bin/bash
# old.sh: builds the CLI of the last release's tag as ~/cli-old, then puts the tree back.
h=$(git rev-parse HEAD); git fetch -q --filter=blob:none upstream refs/tags/v0.73.0 && git checkout -q --detach FETCH_HEAD || exit 1
bash ~/keep.sh cli-old; r=$?; git checkout -q -- . ; git checkout -q --detach $h || exit 1; ~/cli-old --version; exit $r

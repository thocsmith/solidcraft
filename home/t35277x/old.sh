#!/bin/bash
# old.sh: builds the CLI of main 9cfd7e8b9f (the main merged into the head, alone) as ~/cli-old, then puts the tree back.
m=9cfd7e8b9f6385b5112cad676a62fc05484451ce
h=$(git rev-parse HEAD); git fetch -q --filter=blob:none upstream $m && git checkout -q --detach $m || exit 1
[ "$(git rev-parse HEAD)" = $m ] || exit 1
bash ~/keep.sh cli-old; r=$?; git checkout -q -- . ; git checkout -q --detach $h || exit 1; ~/cli-old --version; exit $r

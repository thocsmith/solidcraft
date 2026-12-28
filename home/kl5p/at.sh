#!/bin/bash
# at.sh NAME REMOTE REF: builds the CLI of that commit as ~/cli-NAME, then puts the tree back.
h=$(git rev-parse HEAD); git fetch -q --filter=blob:none "$2" "$3" && git checkout -q --detach FETCH_HEAD || exit 1
git log -1 --oneline; bash ~/keep.sh cli-$1; r=$?; git checkout -q -- . ; git checkout -q --detach $h || exit 1; exit $r

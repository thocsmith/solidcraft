#!/bin/bash
# main.sh: builds the CLI of the main merged into the head as ~/cli-main, then puts the tree back.
h=$(git rev-parse HEAD); git fetch -q --filter=blob:none upstream 9419159271f865b3e5e032555d5a48e052f01b95 && git checkout -q --detach FETCH_HEAD || exit 1
bash ~/keep.sh cli-main; r=$?; git checkout -q -- . ; git checkout -q --detach $h || exit 1; ~/cli-main --version; exit $r

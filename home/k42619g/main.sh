#!/bin/bash
# main.sh: builds the CLI of the main merged into the head as ~/cli-main, then puts the tree back.
h=$(git rev-parse HEAD); git fetch -q --filter=blob:none upstream eb563134255136a8b5219658dd0ee3a2965fe3c3 && git checkout -q --detach FETCH_HEAD || exit 1
bash ~/keep.sh cli-main; r=$?; git checkout -q -- . ; git checkout -q --detach $h || exit 1; ~/cli-main --version; exit $r

#!/bin/bash
# old.sh: builds the CLI of the main merged into the head as ~/cli-main, then puts the tree back.
h=$(git rev-parse HEAD); git fetch -q --filter=blob:none upstream 9881753cccc9802eaa1db631dd5b751b7db55b49 && git checkout -q --detach FETCH_HEAD || exit 1
bash ~/keep.sh cli-main; r=$?; git checkout -q -- . ; git checkout -q --detach $h || exit 1; ~/cli-main --version; exit $r

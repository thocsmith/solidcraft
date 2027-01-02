#!/bin/bash
# old.sh: builds the CLI of the commit before the change as ~/cli-old, then puts the tree back.
h=$(git rev-parse HEAD); o=5f2986c84bf7ad8d9be9f97bc464330b3de8d899
git cat-file -e $o^{commit} 2>/dev/null || git fetch -q --filter=blob:none upstream refs/pull/43415/head || exit 1
git checkout -q --detach $o || exit 1
bash ~/keep.sh cli-old; r=$?; git checkout -q -- . ; git checkout -q --detach $h || exit 1; ~/cli-old --version; exit $r

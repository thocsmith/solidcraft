#!/bin/bash
# Merge upstream/main into the tree's HEAD; on a conflict, name the files, abort and fail, so the tree stays usable.
git -c user.name=ci -c user.email=ci@localhost merge -q --no-edit upstream/main && exit 0
echo "CONFLICT in:"; git diff --name-only --diff-filter=U; git merge --abort; exit 1

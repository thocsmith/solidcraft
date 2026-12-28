#!/bin/bash
# vs-main.sh HEAD MAIN: the command line of main and of the branch, one after the other in one build folder
set -e
git cat-file -e $2 2>/dev/null || git fetch -q --depth 1 https://github.com/tangency-labs/solidcraft $2
git checkout -q --detach $2; git log -1 --format=%H; cargo build -p solidcraft-cli; cp target/debug/solidcraft-cli ~/cli-main
git checkout -q --detach $1; git log -1 --format=%H; touch solidcore/crates/solidcore-offset/src/lib.rs; cargo build -p solidcraft-cli; cp target/debug/solidcraft-cli ~/cli-branch

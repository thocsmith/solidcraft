#!/usr/bin/env bash
# The build folder carried between runs of this branch, in src/ (see scripts/ci/warm_target.py there).
#   target.sh use           after a restore: give unchanged files their old times, so only changes build
#   target.sh use --writer  the same, in the job that saves the folder afterwards
#   target.sh trim          before a save: drop linked programs, which no later build reads
set -euo pipefail
cd "$GITHUB_WORKSPACE/src"
case "$1" in
  use) python3 -I scripts/ci/warm_target.py prepare --target target "${@:2}" ;;
  trim)
    rm -rf target/nextest target/tmp target/*/incremental target/*/examples
    # Programs have no extension and are big; build scripts live elsewhere (target/*/build).
    # Newer trees have no deps folder: then there is nothing here to drop.
    for deps in target/*/deps; do
      if [ -d "$deps" ]; then find "$deps" -maxdepth 1 -type f ! -name '*.*' -size +1M -delete; fi
    done
    find target -maxdepth 2 -type f -size +1M ! -name '.*' -delete
    du -sh target ;;
esac

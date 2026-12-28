#!/bin/bash
# run in solidcore/: the panic-site check against main's solidcore
base=$(git -c user.name=ci -c user.email=ci@localhost commit-tree $(git rev-parse upstream/main:solidcore) -m base); python3 -I scripts/ci/check_panic_sites.py --base $base

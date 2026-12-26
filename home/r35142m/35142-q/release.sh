#!/bin/bash
# release.sh: the project's own 0.73.0 Linux CLI into ~/35142-q/release/, checked against the digest its release page gives
set -e; cd ~/35142-q; f=solidcraft-cli-0.73.0-linux-x86_64.tar.gz
curl -fsSL -o $f https://github.com/tangency-labs/solidcraft/releases/download/v0.73.0/$f
echo "7ac0b38256450bc4579180b43885e1dad7d8a4d64adb0f0e459bbb84c2e9e168  $f" | sha256sum -c -
mkdir -p release; tar -xzf $f -C release; x=$(find release -name solidcraft-cli -type f | head -1); ln -sf "$PWD/$x" release/cli; release/cli --version

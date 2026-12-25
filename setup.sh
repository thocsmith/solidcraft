#!/usr/bin/env bash
# Make room on a standard GitHub runner: free disk, a swap file for the big test crates, and the
# packages the app's pictures need (`setup.sh gpu`, `setup.sh window`).
set -euo pipefail
df -h / | tail -1
sudo rm -rf /usr/share/dotnet /usr/local/lib/android /opt/ghc /usr/local/.ghcup /opt/hostedtoolcache/CodeQL /usr/share/swift /usr/local/share/powershell &
wait
if [ "${1:-}" != window ]; then
  sudo swapoff -a || true
  sudo rm -f /swapfile /mnt/swapfile
  sudo fallocate -l 20G /swapfile && sudo chmod 600 /swapfile && sudo mkswap /swapfile >/dev/null && sudo swapon /swapfile
fi
case "${1:-}" in
  gpu) sudo apt-get update -q >/dev/null && sudo apt-get install -yq --no-install-recommends mesa-vulkan-drivers libvulkan1 >/dev/null ;;
  window) sudo apt-get update -q >/dev/null && sudo apt-get install -yq --no-install-recommends mesa-vulkan-drivers libvulkan1 xvfb \
    libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6 libxrandr2 >/dev/null ;;
esac
free -g | sed -n 2,3p
df -h / | tail -1

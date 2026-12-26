set -e
mkdir -p ~/bins; cp target/debug/solidcraft-cli ~/bins/new
git fetch -q --depth 1 origin fc1eaca9a58a4f55cf4ce54070db9de2b2fd5bb0
git checkout -q fc1eaca9a58a4f55cf4ce54070db9de2b2fd5bb0 -- crates solidcore
cargo build -p solidcraft-cli
cp target/debug/solidcraft-cli ~/bins/old
git checkout -q HEAD -- crates solidcore

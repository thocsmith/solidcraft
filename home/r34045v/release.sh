set -e
mkdir -p ~/rel ~/bins; cd ~/rel
curl -fsSLO https://github.com/tangency-labs/solidcraft/releases/download/v0.73.0/solidcraft-cli-0.73.0-linux-x86_64.tar.gz
tar xf solidcraft-cli-0.73.0-linux-x86_64.tar.gz
cp "$(find . -name solidcraft-cli -type f | head -1)" ~/bins/rel; chmod +x ~/bins/rel; ~/bins/rel --version

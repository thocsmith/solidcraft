mkdir -p ~/bins && cp target/debug/solidcraft-cli ~/bins/new
set -e
mkdir -p ~/rel; cd ~/rel; curl -fsSLO https://github.com/tangency-labs/solidcraft/releases/download/v0.73.0/solidcraft-cli-0.73.0-linux-x86_64.tar.gz; tar xf solidcraft-cli-0.73.0-linux-x86_64.tar.gz 2>/dev/null || unzip -q solidcraft-cli-0.73.0-linux-x86_64.tar.gz
find . -name solidcraft-cli -type f | head -1 | xargs -I{} cp {} ~/bins/rel; chmod +x ~/bins/rel; ~/bins/rel --version

#!/bin/bash
# print.sh SHA [cli]: what the arc wall up to sheets at its start and beside it builds and says, at SHA itself.
set -e
was=$(git rev-parse HEAD); f=crates/kernel-solidcore/src/surface_extend.rs
git cat-file -e "$1^{commit}" 2>/dev/null || git fetch -q --depth 1 https://github.com/tangency-labs/solidcraft "$1"
git restore . ; git switch -q --detach "$1"; echo "AT $(git rev-parse HEAD)"
python3 - "$f" ~/very-end.rs <<'P'
import sys
s=open(sys.argv[1]).read(); k="    fn arc_wall() -> Body {\n"; assert s.count(k)==1
open(sys.argv[1],"w").write(s.replace(k,open(sys.argv[2]).read()+k))
P
ok=0
cargo test -p solidcraft-kernel-solidcore --lib -- very_end_prints --nocapture --test-threads=1 > /tmp/o 2>&1 || ok=1
grep -E '^error|^ +--> |CASE|VERTEX|panicked|^test ' /tmp/o | cut -c1-700
git restore $f; touch $f
if [ "$2" = cli ]; then
  for n in end y15 beside; do
    echo "CLI $n"; cargo run -q -p solidcraft-cli -- run ~/ve-$n.json --results --quiet --json-out /tmp/$n.json 2>&1 | tail -3 | cut -c1-600 || true
    python3 - /tmp/$n.json <<'P' || true
import json,sys
d=json.load(open(sys.argv[1])); w=[b for b in d[-1]["bodies"] if b["name"]=="W"][0]
print("  area/40", w["area_mm2"]/40, w["kernel"], "WARNING:", d[-2].get("warning"), d[-2].get("warnings"))
P
  done
fi
git switch -q --detach "$was"; echo "BACK AT $(git rev-parse HEAD)"; exit $ok

#!/bin/bash
# time.sh CLI...: the loft step's time and the net's size, three runs each, for the two "time" cases (time1.json: a 120 deg arc and a wave of 500 fit points; time2.json: three sections). Copy with time1.json and time2.json.
cd "$(dirname "$0")" || exit 1
for f in time1.json time2.json; do for x in "$@"; do for i in 1 2 3; do
$x run $f --quiet --results 2>&1 | python3 -I -c "import json,sys
r=json.load(sys.stdin); print('$f loft ms',[x['ms'] for x in r if isinstance(x,dict) and 'ms' in x][-1],'$x')" || exit 1
done; done; done

#!/bin/bash
# run.sh NEW_FOLDER [lanes] [name part] : every job in jobs.json, each with a fresh Flash and a fresh hidden Chrome.
cd "$(dirname "$0")/../.." || exit 1
out=$1 lanes=${2:-4} part=$3
mkdir "$out" || exit 1
export FLASH_SHELL=$PWD/tests/cases/shell OUT=$out
export FLASH_NODE=${FLASH_NODE:-$(command -v node)}
python3 -c "import json,sys;[print(j['name'],end='\0') for j in json.load(open('tests/web/jobs.json')) if sys.argv[1] in j['name']]" "$part" |
  xargs -0 -P "$lanes" -I{} bash -c 'FLASH_TRACE="$OUT/$1.trace" engine/target/debug/examples/web tests/web/jobs.json "$1" exact > "$OUT/$1.txt" 2> "$OUT/$1.err"' _ {}
/bin/cat "$out"/*.txt | grep -E '^(PASS|FAIL)' | sort
echo "Each job's full trace: python3 scripts/trace.py $out/NAME.trace"
echo "$(/bin/cat "$out"/*.txt | grep -c ^PASS) of $(/bin/ls "$out"/*.txt | wc -l | tr -d ' ') whole jobs done"

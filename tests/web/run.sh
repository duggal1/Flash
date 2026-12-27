#!/bin/bash
# run.sh NEW_FOLDER [lanes] [name part] : every job in jobs.json, each with a fresh Flash and a fresh hidden Chrome.
set -o pipefail
umask 077
cd "$(dirname "$0")/../.." || exit 1
out=$1 lanes=${2:-1} part=$3
mkdir "$out" || exit 1
export FLASH_REX=/usr/bin/false FLASH_SHELL=$PWD/tests/cases/shell OUT=$out
export FLASH_NODE=${FLASH_NODE:-$(command -v node)}
python3 -c "import json,sys;[print(j['name'],end='\0') for j in json.load(open('tests/web/jobs.json')) if sys.argv[1] in j['name']]" "$part" |
  xargs -0 -P "$lanes" -I{} bash -c '
    FLASH_TRACE="$OUT/$1.trace" "${FLASH_WEB:-engine/target/debug/examples/web}" tests/web/jobs.json "$1" exact > "$OUT/$1.txt" 2> "$OUT/$1.err"
    case $? in 0) exit 0 ;; 1) exit 1 ;; *) exit 255 ;; esac' _ {}
status=$?
/bin/cat "$out"/*.txt | grep -E '^(PASS|FAIL)' | sort
echo "Each job's full trace: python3 scripts/trace.py $out/NAME.trace"
python3 - "$out" "$part" <<'PY' || exit 1
import json, pathlib, re, sys
out = pathlib.Path(sys.argv[1])
names = [j['name'] for j in json.load(open('tests/web/jobs.json')) if sys.argv[2] in j['name']]
if not names:
    sys.exit('No matching jobs')
passed = recorded = 0
for name in names:
    path = out / (name + '.txt')
    if path.is_file():
        rows = re.findall(r'^(PASS|FAIL) ' + re.escape(name) + r' [\d.]+s ', path.read_text(), re.M)
        if len(rows) == 1:
            recorded += 1
            passed += rows[0] == 'PASS'
print(f'{passed} of {len(names)} passed, {len(names)-recorded} missing or incomplete')
sys.exit(int(passed != len(names)))
PY
exit "$status"

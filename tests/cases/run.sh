#!/bin/bash
# run.sh BINARY NEW_FOLDER [only] : all 500 cases using LANES workers. `only` is a list like 161,162,300-320.
# Works in a new folder every time and deletes nothing.
set -e
umask 077
cd "$(dirname "$0")/../.." || exit 1
bin=$1 out=$2 only=$3
[[ $bin = /* ]] || bin="$PWD/$bin"
[[ $out = /* ]] || out="$PWD/$out"
[[ -x "$bin" ]] || { echo "Missing case runner: $bin" >&2; exit 1; }
mkdir "$out" || exit 1
before=$PWD/tests/cases/before.txt
export FLASH_REX=/usr/bin/false FLASH_SHELL=$PWD/tests/cases/shell
python3 tests/cases/worlds.py > "$out/worlds.json"
ONLY=$only OUT=$out LANES=${LANES:-1} python3 - <<'P'
import csv,os
out,lanes=os.environ["OUT"],int(os.environ["LANES"]); want=set()
for part in filter(None,os.environ["ONLY"].split(",")):
    a,_,b=part.partition("-"); want|=set(range(int(a),int(b or a)+1))
groups={}
for r in csv.DictReader(open("docs/history/use-cases.csv")):
    if not want or int(r["Case"]) in want: groups.setdefault(r["Domain"],[]).append(r)
load=[[] for _ in range(lanes)]
for rows in sorted(groups.values(),key=len,reverse=True): min(load,key=len).extend(rows)
for i,rows in enumerate(load):
    if rows: open(f"{out}/lane.{i}.tsv","w").writelines(f"{r['Case']}\t{r['Domain']}\t{r['Spoken request']}\n" for r in rows)
P
for lane in "$out"/lane.*.tsv; do
  home=$(mktemp -d "$out/home.XXXXXX"); mkdir -p "$home"/{Downloads,Documents/Mars,Desktop,Pictures,.Trash,project}
  cp -R tests/cases/project/. "$home/project/"
  printf '%s\n' 'Report draft: Voice latency' 'Question: How long do people wait before repeating themselves?' 'Evidence and conclusion pending.' > "$home/Documents/Report draft.txt"
  (cd "$home/Documents" && echo a > budget-2026.xlsx && echo b > "report copy.docx" && echo same > photo-1.png && cp photo-1.png "photo-1 copy.png" && echo p > Plan.pdf && echo x > notes.txt && zip -q archive.zip notes.txt
   cd ../project && printf 'one\ntwo\nthree\n' > build.log && printf 'one\n2\nthree\n' > build.old.log && export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1; git init -q . && git add . && git -c user.name=t -c user.email=t@t commit -qm "First commit")
  (cd "$home" && FLASH_BEFORE=$before BENCH_HOME=$home FLASH_SHELL_HOME=$home "$bin" "$out/worlds.json" "$lane" "${lane%.tsv}.jsonl" > "${lane%.tsv}.log" 2>&1) &
done; wait
python3 tests/cases/score.py "$out"

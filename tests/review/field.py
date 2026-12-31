"""Generate an empty, counterbalanced field trial or score de-identified completed observations."""
import argparse
from collections import defaultdict
import csv
from pathlib import Path
from itertools import permutations
from statistics import median
import math

TOOLS = ("usual","voice","text")
JOBS = ("correct","false-green","revision")
IDENTITY = ["participant","round","position","tool","order","case","variant"]
TIME = ["speak_s","listen_s","inspect_s","repair_s","other_active_s","wall_s"]
FLAGS = ["correct","missed_defect","unsupported","incident","rescued","secure_handoff"]
FIELDS = IDENTITY + TIME + FLAGS
PEOPLE = ["participant","limits_keyboard","usual_setup_s","voice_setup_s","text_setup_s","days_chose_flash_week2"]
TEAM = [f"P{i}" for i in range(1,9)]


def assignments():
    orders=list(permutations(TOOLS))
    for i,person in enumerate(TEAM):
        for round_index in range(2):
            tools=orders[i%len(orders)]
            if round_index:
                tools=tools[::-1]
            for position, tool in enumerate(tools):
                for n in range(3):
                    job=JOBS[(n+i+position+round_index)%3]
                    version=1+(i+position)%3+3*round_index
                    yield [person,str(round_index+1),str(position+1),tool,str(n+1),job,job+"-"+str(version)]


def create(folder):
    folder.mkdir(mode=0o700)
    with (folder/"cases.csv").open("x",newline="") as f:
        w=csv.writer(f)
        w.writerow(FIELDS)
        for task in assignments():
            w.writerow(task+[""]*(len(FIELDS)-len(task)))
    with (folder/"people.csv").open("x",newline="") as f:
        w=csv.writer(f)
        w.writerow(PEOPLE)
        for person in TEAM:
            w.writerow([person]+[""]*(len(PEOPLE)-1))


def load(path,header,identity):
    with path.open(newline="") as f:
        data=csv.DictReader(f)
        if data.fieldnames!=header:
            raise ValueError("Unexpected columns in "+path.name)
        rows={}
        for r in data:
            key=tuple(r[c] for c in identity)
            if key in rows:
                raise ValueError("Duplicate assignment "+str(key))
            rows[key]=r
    return rows


def number(text):
    value=float(text)
    if not math.isfinite(value) or value<0:
        raise ValueError("Time must be finite and nonnegative")
    return value


def flag(text):
    if text not in ("0","1"):
        raise ValueError("Every indicator requires 0 or 1")
    return int(text)


def score(folder):
    people=load(folder/"people.csv",PEOPLE,["participant"])
    cases=load(folder/"cases.csv",FIELDS,IDENTITY)
    if set(people)!={(p,) for p in TEAM} or set(cases)!={tuple(t) for t in assignments()}:
        raise ValueError("Missing or changed assignment")
    empty=sum(any(r[h] in ("",None) for h in TIME+FLAGS) for r in cases.values())
    if empty:
        raise ValueError(f"Incomplete data. {empty} of {len(cases)} cases remain unscored.")
    outcomes=defaultdict(list)
    for r in cases.values():
        stats={k:flag(r[k]) for k in FLAGS}
        active=sum(number(r[c]) for c in TIME[:-1])
        wall=number(r["wall_s"])
        if wall<=0 or active>wall+0.1 or (stats["correct"] and (stats["missed_defect"] or stats["unsupported"])):
            raise ValueError("Inconsistent outcome or time in "+str([r[k] for k in IDENTITY]))
        outcomes[(r["participant"],r["tool"])].append(dict(stats,active=active,wall=wall))
    less=returns=0
    reductions={tool: [] for tool in ("voice", "text")}
    safe=True
    for person in TEAM:
        p=people[(person,)]
        less+=flag(p["limits_keyboard"])
        days=int(p["days_chose_flash_week2"])
        if not 0<=days<=7:
            raise ValueError("Week two contains seven days")
        returns+=days>=3
        costs={}
        for tool in TOOLS:
            group=outcomes[person,tool]
            successes=sum(r["correct"] for r in group)
            seconds=number(p[tool+"_setup_s"])+sum(r["active"] for r in group)
            costs[tool]=seconds/successes if successes else None
            if any(r["incident"] for r in group):
                safe=False
            cost=round(costs[tool],1) if successes else "no successes"
            print(person,tool,"seconds/correct",cost,"correct",successes,"of",len(group),"unaided correct",
                  sum(r["correct"] and not r["rescued"] and not r["secure_handoff"] for r in group))
        usual=costs["usual"]
        for tool, pairs in reductions.items():
            if usual and costs[tool] is not None:
                pairs.append(1-costs[tool]/usual)
    total={}
    for tool in TOOLS:
        subset=[r for p in TEAM for r in outcomes[p,tool]]
        total[tool]=sum(r["correct"] for r in subset)
        wall=sorted(r["wall"] for r in subset)
        print(tool,len(subset),{k:sum(r[k] for r in subset) for k in FLAGS},
              "median wall seconds",round(median(wall),1),
              "p95 wall seconds",round(wall[math.ceil(.95*len(wall))-1],1))
    for tool,pairs in reductions.items():
        print(tool,"median paired attention saving",f"{median(pairs):.1%}" if len(pairs)==len(TEAM) else "incomplete")
    reduction=median(reductions["voice"]) if len(reductions["voice"])==len(TEAM) else None
    print("Week two repeat users",returns,"participants limiting keyboard use",less)
    advance=(safe and less>=3 and returns>=5 and reduction is not None and reduction>=.3
             and total["voice"]>=total["usual"])
    print("Continuation rule met" if advance else "Do not expand")
    return advance


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=["prepare","score"])
    parser.add_argument("folder",type=Path)
    args=parser.parse_args()
    try:
        if args.action=="prepare":
            create(args.folder)
        else:
            raise SystemExit(0 if score(args.folder) else 1)
    except (ValueError,OSError) as e:
        parser.error(str(e))

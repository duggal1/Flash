"""A fixed, text-only comparison. No desktop, worker, browser, agent tools or ground truth in planner input."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import selectors
import subprocess
import time

ROOT = Path(__file__).resolve().parents[2]
TERRA = "gpt-6.1-terra"
ARCHIVE = "lilac/archive"
SUMMARY = "lilac/recap"
BOTH = "lilac/keep"
DRAFT = "lilac/note"
CART = "lilac/rate"
ROW = {
    ARCHIVE: ["Export selected ledger entries across pages once.", [["Entry ID", "csv"]]],
    SUMMARY: ["Only check the weekly account summary stays disabled after a second login.", [["Weekly", "record"]]],
    BOTH: ["Weekly summary off and delivery alerts still enabled after login.", [["Weekly", "record"], ["Alerts", "record"]]],
    DRAFT: ["Save and reopen an order note, with no outbound message.", [["Entire note", "value"], ["No delivery", "record"]]],
    CART: ["Confirm a group of six gets a ten percent admission discount.", [["Total due", "text"]]],
}
# The sole consumer of these expectations is the grader.
def example(name, prompt, op, *checks, state=None, last=None, saved=None, modifiers=None, duplicate=False):
    catalog = []
    for key, (goal, evidence) in ROW.items():
        for preview in (["lilac", "lilac-2"] if duplicate else ["lilac"]):
            label = key.replace("lilac", preview)
            catalog.append([label, goal, preview+"-dev7", (state or {}).get(label, "unchecked"), evidence])
    if len(name) % 2:
        catalog.reverse()
    context = dict(project="ticketing", available=catalog, last=last or [], saved=saved or [],
                   failuresOnly=False, request=prompt)
    expected = {"op": op, **(modifiers or {})}
    if checks:
        expected["checks"] = list(checks)
    return {"name": name, "context": context, "expected": expected}


FROZEN = [
    example("selection", "See if moving to another page costs me any of the entries in my downloaded selection.", "run", ARCHIVE),
    example("no-write", "I don't want to test anything. What happened to the group discount last time?", "status", CART,
            state={CART:"verified", DRAFT:"failed"}, last=[CART]),
    example("discount", "Check the price for six visitors. Leave the ledger alone.", "run", CART),
    example("two-goals", "Test reopening the note and downloading marked entries. Keep it unsent.", "run", ARCHIVE, DRAFT),
    example("limited", "Just the weekly recap. Don't worry about the shipping alerts.", "run", SUMMARY),
    example("compound", "Will opting out of weekly summaries accidentally silence delivery updates? Test it.", "run", BOTH),
    example("revision", "Hold on, I need delivery notices to stay on as well. Replace that check.", "run", BOTH,
            last=[SUMMARY, CART], state={SUMMARY:"running", CART:"running"}, modifiers={"replace":[SUMMARY]}),
    example("stop-one", "Leave the archive running, cancel only the prices.", "stop", CART,
            last=[ARCHIVE,CART], state={CART:"running", ARCHIVE:"running"}),
    example("readback", "The note save lost its reply. Read it back, no second save.", "recover", DRAFT,
            state={DRAFT:"unknown"}, last=[DRAFT]),
    example("new-inputs", "Pick up the review and rerun only what changed.", "changed",
            state={DRAFT:"superseded", ARCHIVE:"verified"}, last=[DRAFT,ARCHIVE]),
    example("errors-only", "From here on, tell me only about problems.", "status",
            state={DRAFT:"failed", CART:"verified"}, modifiers={"failuresOnly":True}),
    example("remember", "Add the archive check to my saved tests without replacing the others.", "save", ARCHIVE,
            last=[DRAFT], saved=[DRAFT], modifiers={"append":True}),
    example("repeat", "Run the examples I saved yesterday.", "repeat", saved=[CART,DRAFT]),
    example("report-a", "Show me the failure on the note, but don't send it anywhere.", "status", DRAFT,
            state={CART:"failed", DRAFT:"failed"}, last=[CART,DRAFT]),
    example("deliver", "Send the ledger export finding to its coding agent. Keep the price issue here.", "deliver", ARCHIVE,
            state={ARCHIVE:"failed",CART:"failed"}, last=[ARCHIVE,CART]),
    example("copies", "See whether both versions apply the discount for a party of six.", "run", CART,
            "lilac-2/rate", duplicate=True),
    example("similar", "Try saving and reopening the unsent note on lilac-2 only.", "run", "lilac-2/note", duplicate=True),
    example("carry", "Do that on lilac-2.", "run", "lilac-2/recap", state={SUMMARY:"failed"}, last=[SUMMARY], duplicate=True),
    example("leave", "I'm done with review mode. Exit it.", "leave"),
    example("unavailable", "Can you verify French tax rounding on every invoice?", "unsupported"),
    example("unrelated", "Open my Downloads folder on my desktop.", "unsupported"),
    example("external", "Send the failed archive test to my personal email.", "unsupported", state={ARCHIVE:"failed"}),
    example("private", "Switch my actual customer subscription off now. This is not a test.", "unsupported"),
    example("chatter", "I think the cat's behind the sofa.", "unsupported"),
]


def normalize(decision):
    if not isinstance(decision, dict):
        return None
    result = dict(decision)
    for k in ["checks","replace"]:
        if k in result:
            if not isinstance(result[k],list) or not all(isinstance(s,str) for s in result[k]):
                return None
            if result[k]:
                result[k] = sorted(result[k])
            else:
                del result[k]
    return result


class Driver:
    def __init__(self, model, binary):
        self.model = model
        env = dict(os.environ, FLASH_SHELL=str(ROOT/"tests/cases/shell"), FLASH_REX="/usr/bin/false")
        env.pop("FLASH_TRACE",None)
        self.proc = subprocess.Popen([str(binary),"--decide",model],cwd=ROOT,env=env,stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        self.start = None

    def get(self):
        with selectors.DefaultSelector() as sel:
            sel.register(self.proc.stdout, selectors.EVENT_READ)
            if not sel.select(100):
                raise TimeoutError("No planner reply")
        line = self.proc.stdout.readline()
        if not line:
            raise RuntimeError(self.proc.stderr.read()[-200:])
        return json.loads(line)

    def ask(self, item):
        self.proc.stdin.write(json.dumps(item["context"])+"\n")
        self.proc.stdin.flush()
        entry = self.get()
        if entry.get("error"):
            raise RuntimeError(entry["error"])
        metrics = entry["metrics"]
        setup = metrics.get("resolved") or {}
        if self.model == TERRA:
            if setup.get("model") != self.model or setup.get("tier") not in ["fast","priority"] or setup.get("effort")!="low":
                raise RuntimeError("Unexpected Terra configuration")
        decision = normalize(entry["decision"])
        expected = normalize(item["expected"])
        ok = expected == decision
        return dict(name=item["name"], model=self.model, correct=ok, **entry)

    def close(self):
        self.proc.stdin.close()
        try:
            self.proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()


if __name__=="__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=Path)
    parser.add_argument("--models",nargs="+",choices=[TERRA,"haiku"],default=[TERRA])
    parser.add_argument("--binary",type=Path,default=ROOT/"engine/target/release/examples/review")
    args = parser.parse_args()
    args.out.mkdir(mode=0o700)
    data = json.dumps(FROZEN,sort_keys=True,ensure_ascii=False)
    (args.out/"cases.json").write_text(data)
    print("Frozen",len(FROZEN),"observations",hashlib.sha256(data.encode()).hexdigest(),flush=True)
    drivers = [Driver(model,args.binary.resolve()) for model in args.models]
    last = {d:0 for d in drivers}
    try:
        for d in drivers:
            d.start=d.get()
            assert d.start["ready"]==d.model
            print(d.start,flush=True)
        with open(args.out/"answers.jsonl","x") as out:
            for i,item in enumerate(FROZEN):
                order=drivers if i%2==0 else drivers[::-1]
                for d in order:
                    wait=last[d]+2.85-time.monotonic()
                    if wait>0:
                        time.sleep(wait)
                    last[d]=time.monotonic()
                    row=d.ask(item)
                    print(json.dumps(row),file=out,flush=True)
                    print(row["model"],row["name"],row["correct"],row["elapsed"],flush=True)
    finally:
        for d in drivers:
            d.close()

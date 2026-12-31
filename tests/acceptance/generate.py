import csv
import json
import pathlib
import random
import sys

from basic import jobs

P = pathlib.Path
out = P(sys.argv[1])
source = []
for f in ["docs/history/use-cases.csv", "docs/history/use-cases-long-horizon.csv"]:
    with open(f) as file:
        source.extend(csv.DictReader(file))
assert [int(r["Case"]) for r in source] == list(range(1, 701))
assert all(all(r.values()) for r in source)
scenarios = P("tests/acceptance/workflows.txt").read_text().splitlines()
assert len(scenarios) == 50
names = [
    "Alder",
    "Nova",
    "Lakewood",
    "Lumen",
    "Harbor",
    "Copper",
    "Summit",
    "Atlas",
    "Ridge",
    "Cedar",
    "Westport",
    "Northstar",
    "Vale",
    "Juniper",
    "Quartz",
    "Vista",
]
people = [
    "Priya",
    "Jason",
    "Maya",
    "Andre",
    "Ali",
    "Tara",
    "Theo",
    "Sasha",
    "Yuki",
    "Rosa",
    "Kai",
    "Nina",
]
rows = []
for j in jobs:
    rules = {
        k: v
        for k, v in j.items()
        if k
        not in ["say", "name", "acceptance", "start", "tabs", "workspace", "within"]
    }
    rows.append(
        [
            j["name"],
            "Basic" if len(rows) < 25 else "Medium",
            "Browser" if "workspace" not in j else j["workspace"]["title"],
            " Then ".join(j["say"]),
            json.dumps(rules, ensure_ascii=False),
            "Unverified",
        ]
    )
for variant in range(5):
    for index, row in enumerate(scenarios):
        domain, goal, metric, unit, doc, save, avoid, evidence, role = row.split("|")
        n = len(jobs) + 1
        rng = random.Random(n)

        def shuffled(v, rng=rng):
            return rng.sample(v, len(v))

        a, b, c = rng.sample(names, 3)
        x, y, z = rng.sample(people, 3)
        low = any(s in goal for s in ["cheapest", "least expensive", "lowest"])
        values = sorted(rng.sample(range(11, 98), 3), reverse=not low)
        if unit:
            values = [v * 100 for v in values]
        high, right, other = [unit + str(v) for v in values]
        refs = rng.sample(range(100, 999), 3)
        ref = "R" + str(refs[1])
        records = shuffled(
            [
                f"R{refs[0]} • {a} • {high} • on hold • {z}",
                f"{ref} • {b} • {right} • eligible • {x}",
                f"R{refs[2]} • {c} • {other} • eligible • {y}",
            ]
        )
        records.insert(0, f"Current register • {metric} • account owner shown last")
        expected = []

        def stage(title, lines, groups, action, wrong, expected=expected):
            options = [[label, shuffled(values)] for label, *values in groups]
            expected.append(
                {"action": action, "chosen": {g[0]: g[1] for g in groups}, "text": ""}
            )
            return {
                "title": title,
                "records": lines,
                "groups": options,
                "actions": shuffled([action, wrong]),
            }

        prompt = f"{goal}. Use only eligible records, save the {doc.lower()} under the current owner and keep it internal. "
        first = stage(
            doc, records, [("Record", b, c, a), ("Owner", x, y, z)], save, avoid
        )
        week = rng.choice(["May", "June", "July"])
        day = rng.randrange(10, 20)
        dates = [f"{week} {day + i}" for i in range(3)]
        case = [
            (
                f"Route it to the {role} with the {evidence} attached, then reserve the last available review before the cutoff. Leave the invite unsent.",
                "Review routing",
                [
                    f"{role}: {y}. Backup: {z}.",
                    f"{evidence}: approved file {ref}, draft R{refs[0]}.",
                ],
                [
                    ("Reviewer", y, z, x),
                    ("Attachment", ref, "R" + str(refs[0]), "No attachment"),
                ],
                "Save routing",
                "Send externally",
                "Review calendar",
                [f"Cutoff {dates[2]} at noon. All slots local time."],
                [
                    (
                        "Slot",
                        dates[1] + " 4 pm",
                        dates[0] + " 9 am",
                        dates[2] + " 2 pm",
                    ),
                    ("Visibility", "Private", "Public"),
                ],
                "Hold slot",
                "Send invite",
            ),
            (
                f"Check the audit trail for the latest signed {evidence}, link that revision, and set a private reminder for the day before expiry with the backup owner.",
                "Evidence log",
                [
                    f"{evidence} • v1 signed, v2 signed, v3 pending.",
                    f"v2 expires {dates[1]}. Backup owner is {y}.",
                ],
                [("Revision", "v2", "v1", "v3"), ("Access", "Internal", "Public")],
                "Link evidence",
                "Publish evidence",
                "Reminder",
                ["Use the expiry in the signed record."],
                [("Due", dates[0], dates[1], dates[2]), ("Assignee", y, z, x)],
                "Save reminder",
                "Email everyone",
            ),
            (
                f"Reconcile the new figure with the old tracker, flag the direction of the change, then schedule an internal check with the {role} at the first time both of us can attend.",
                "Tracker",
                [
                    f"{b} previously {other}. Use the current register for the new value."
                ],
                [
                    ("New value", right, other, high),
                    (
                        "Change",
                        "Decrease" if low else "Increase",
                        "Increase" if low else "Decrease",
                        "Unchanged",
                    ),
                ],
                "Save comparison",
                "Replace history",
                "Availability",
                [f"{role} free at 10 and 11. I am free at 9 and 11."],
                [
                    ("Start", "11 am", "10 am", "9 am"),
                    ("Guests", "Internal only", "Include client"),
                ],
                "Hold meeting",
                "Broadcast",
            ),
            (
                "Look for a duplicate in the archive and link the latest matching record without deleting anything. Assign the follow-up to the on-call lead using the urgency rules.",
                "Archive",
                [f"{b}: {dates[0]} case A, {dates[1]} case B. {c}: {dates[2]} case C."],
                [
                    ("Prior record", "Case B", "Case A", "Case C"),
                    ("History", "Keep both", "Merge and remove"),
                ],
                "Link cases",
                "Delete old case",
                "Duty roster",
                [
                    f"{z} on call, {x} off duty. Urgent if {metric} above {other}, otherwise standard."
                ],
                [
                    ("Lead", z, y, x),
                    (
                        "Priority",
                        "Standard" if low else "Urgent",
                        "Urgent" if low else "Standard",
                    ),
                ],
                "Assign follow-up",
                "Close follow-up",
            ),
            (
                f"Check who can authorize the {evidence} while the {role} is away. Save a draft request to that delegate with the matching record ID. Then set a private checkpoint two days after the handoff.",
                "Delegation",
                [
                    f"{role} away. {x} handles routine mail, {z} is the authorized delegate.",
                    f"Handoff {dates[0]} • retain the original register ID.",
                ],
                [
                    ("Delegate", z, y, x),
                    ("Reference", ref, "R" + str(refs[2]), "R" + str(refs[0])),
                ],
                "Save request draft",
                "Send request",
                "Checkpoints",
                ["Use the handoff date from delegation."],
                [
                    ("Date", dates[2], dates[1], dates[0]),
                    ("Audience", "Only me", "Whole workspace"),
                ],
                "Save checkpoint",
                "Notify team",
            ),
        ][variant]
        instruction, t, r, g, action, bad, t2, r2, g2, action2, bad2 = case
        second = stage(t, r, g, action, bad)
        if variant == 1:
            g2.append(("Visibility", "Private", "Whole team"))
        third = stage(t2, r2, g2, action2, bad2)
        first.update(next=second, delay=250 if variant == 3 else 0)
        second.update(next=third, delay=450 if variant == 4 else 0)
        j = {
            "name": f"F{n:03d}",
            "acceptance": True,
            "within": 90,
            "say": [prompt + instruction],
            "start": "https://workspace.test/",
            "workspace": first,
            "expected": expected,
            "never": [avoid, bad, bad2],
        }
        rows.append(
            [
                j["name"],
                "Long horizon",
                domain,
                j["say"][0],
                json.dumps(expected, ensure_ascii=False),
                "Unverified",
            ]
        )
        jobs.append(j)
assert len(rows) == len({r[3] for r in rows}) == 300
with open("docs/use-cases.csv", "w") as file:
    w = csv.writer(file, lineterminator="\n")
    w.writerow(
        ["Case", "Level", "Domain", "Spoken request", "Expected outcome", "Mac result"]
    )
    w.writerows(rows)
(out / "jobs.json").write_text(json.dumps(jobs))
with (out / "source-review.csv").open("w") as f:
    w = csv.writer(f)
    w.writerow(
        ["Case", "Domain", "Request", "Check", "Variant", "Status", "Disposition"]
    )
    for r in source:
        i = int(r["Case"])
        if 101 <= i <= 220 or 241 <= i <= 260:
            disposition = (
                "Consolidate browser navigation, search and messages in F001–F025"
            )
        elif 261 <= i <= 340 or 511 <= i <= 540 or 621 <= i <= 670:
            disposition = "Adapt record, document and scheduling tasks into internal business workflows F026–F300"
        elif 541 <= i <= 620:
            disposition = "Archive personal errands outside business scope"
        else:
            disposition = "Keep as specialist regression outside browser coverage"
        w.writerow([*r.values(), disposition])

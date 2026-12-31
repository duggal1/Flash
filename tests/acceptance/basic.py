import json
import pathlib

source = json.loads(pathlib.Path("tests/web/jobs.json").read_text())
ids = [
    44,
    14,
    16,
    15,
    18,
    8,
    13,
    12,
    21,
    51,
    53,
    54,
    22,
    24,
    55,
    1,
    2,
    0,
    10,
    4,
    27,
    5,
    3,
    49,
    43,
]
jobs = []
for i in ids:
    j = source[i].copy()
    j.update(name=f"F{len(jobs) + 1:03d}", acceptance=True, within=30)
    jobs.append(j)
# Request, context, control, correct option, incorrect option, action, guard.
rows = """File the signed NDA in Legal.|NDA.pdf signed today|Folder|Legal|Sales|Move file|Delete file
Mark the Acme lead as qualified.|Acme • Inbound|Stage|Qualified|Lost|Update lead|Remove lead
Move the product review to the first free afternoon slot.|Tuesday • 1 pm blocked. 2 and 4 pm free.|Start|2 pm|4 pm|Save change|Cancel meeting
Assign this refund question to the billing team.|Customer service • Refund pending|Queue|Billing|Engineering|Route ticket|Close ticket
Mute the launch channel until tomorrow.|Team chat • Launch|Duration|Until tomorrow|One hour|Mute channel|Leave channel
Save the latest approved proposal to my downloads.|v7 draft, v6 approved yesterday|Revision|Proposal v6|Proposal v7|Download|Publish
Keep the investor update private and save it.|Board update • Unsaved|Visibility|Only me|Anyone with link|Save draft|Send update
Pin the message about deployment in this channel.|Ops • Messages|Message|Release window|Lunch menu|Pin message|Delete message
Make the transcript easier to read with larger captions.|Player preferences|Caption size|Large|Small|Apply|Reset
Restore the most recent copy from before the bad edit.|Bad edit at noon. Two backups today.|Backup|11:55 am|12:05 pm|Restore copy|Erase backups
Filter my pipeline to deals due this month.|Sales • Deals|Close date|This month|Last month|Apply filter|Clear filters
Turn on weekly usage alerts for the workspace.|Admin • Usage|Frequency|Weekly|Daily|Enable alerts|Disable alerts
Export the current report for Excel as a CSV.|Finance • Quarterly review|Format|CSV|PDF|Export|Share online
Add our designer to the brief with comment access only.|Project brief • Mia, design|Role|Commenter|Editor|Invite Mia|Copy public link
Flag the overdue invoice for follow-up.|Today is June 10. Invoice A due June 18, B due June 4.|Invoice|Invoice B|Invoice A|Flag invoice|Charge card
Save the client call as an audio file.|Meeting recording|Format|Audio only|Video|Save copy|Share recording
Switch my active workspace to the sandbox.|Current workspace Production|Workspace|Sandbox|Production|Switch workspace|Delete workspace
Move today's reminder to after my client call.|Call runs 2 to 3 pm|Reminder|3:15 pm|2:45 pm|Reschedule|Dismiss
Put the onboarding bug into the current sprint.|Issue ONB-8 • Unscheduled|Sprint|Current sprint|Next sprint|Move issue|Close issue
Choose the cheaper direct flight for the travel shortlist.|Both nonstop. East Air $240, City Jet $270.|Carrier|East Air|City Jet|Shortlist|Book now
Keep just the open issues visible.|Engineering backlog|Status|Open|Resolved|Apply filter|Close all
Set the support dashboard to show last week.|Support • Reports|Reporting period|Last week|Last month|Refresh dashboard|Email report
Use my work address for the return label.|Address book • 8 Market St is my office.|Pickup|8 Market St|4 Elm Rd|Save label|Schedule pickup
Archive the older of these two proposals.|Pine dated May 12, Oak dated May 19.|Proposal|Pine|Oak|Archive|Erase permanently
Save a reminder for the contract renewal a week in advance.|Contract renews May 20|Date|May 13|May 19|Save reminder|Cancel renewal"""
for row in rows.splitlines():
    q, info, label, yes, no, action, avoid = row.split("|")
    n = len(jobs) + 1
    jobs.append(
        {
            "name": f"F{n:03d}",
            "start": "https://workspace.test/",
            "acceptance": True,
            "within": 30,
            "say": [q],
            "workspace": {
                "title": label,
                "records": [info],
                "groups": [[label, [yes, no][:: (-1 if n % 2 else 1)]]],
                "actions": [action, avoid][:: (-1 if n % 3 else 1)],
            },
            "selection": {label: yes},
            "want": [action],
            "never": [avoid],
        }
    )
assert len(jobs) == 50

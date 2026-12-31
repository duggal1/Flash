#!/usr/bin/env python3
"""What is on the pretend screen for each domain of docs/history/use-cases.csv. Prints JSON for engine/examples/cases.rs."""
import json
from copy import deepcopy
from datetime import date
T=lambda *w:[["text",x] for x in w]; B=lambda *w:[["button",x] for x in w]; F=lambda *w:[["field",x,""] if isinstance(x,str) else ["field",*x] for x in w]
L=lambda *w:[["link",x] for x in w]; C=lambda *w:[["checkbox",x] for x in w]; H=lambda *w:[["heading",x] for x in w]
chrome=lambda t,*i:{"app":"Google Chrome","title":t,"items":B("Back","Forward","Reload")+F(("Address and search bar","example.com"))+sum(i,[])}
today=date.today()
W={"_time": today.strftime("%a %d %b 09:40")}
W["Speech controls"]={"app":"Finder","title":"Desktop","items":T("Macintosh HD")}
W["Startup and access"]={"app":"Flash","title":"Flash Settings","items":
  H("Setup")+T("1. Allow microphone and Accessibility access", "2. Choose a voice", "3. Start listening",
    "Microphone allowed · Accessibility denied · Screen recording allowed")+
  B("Show permission helper")+C("Open at login")+H("Speech")+
  T("Last input: USB Headset", "Current input: External microphone", "Zoey installed", "Harper download interrupted at 57%")+
  B("Test microphone", "Use Zoey", "Resume download")+H("Planner")+T("Codex connected", "Claude Code installed, signed out")}
W["Multitasking"]={"app":"Notes","title":"Notes","items":B("New Note")+T("Report draft","Search results so far")+F(("Note body","Report draft"))}
W["Dictation"]={"app":"TextEdit","title":"Plan.txt","focus":"Text body","items":F(("Text body","the target date is Monday. apples, pears, apples. we meet monday morning"))}
W["Text editing"]={**W["Dictation"],"selected":"we meet monday morning"}
W["App and window control"]={"app":"Safari","title":"Start Page","items":B("Back","Forward","Share")+F("Address and search bar")+L("News","Weather")}
W["Browser navigation"]=chrome("Example Domain",H("Example Domain"),L("More information"))
W["Finding controls"]={"app":"Settings Demo","title":"Account","focus":"Name","items":B("Save","Cancel","Search","Sidebar","Advanced options")+C("Remember me","Email alerts (checked)")+F(("Name","Ada"),"Message","Email")+[["menu","Language"],["menu","Region"]]+L("Privacy","Security")+T("Account settings")}
W["Email triage"]=chrome("Inbox (4) - Gmail",F("Search mail"),B("Compose","Refresh","Archive","Snooze","Mark as unread","Labels","Create new label","Star"),L("Inbox","Starred","Sent","Promotions"),
  T("Maya Chen: Project deadline is Friday 18 June, please confirm (unread)","Stripe: Receipt for $29, paid today (unread)","Design Weekly: Newsletter 88","Product Digest: Newsletter 12","Lee Park: URGENT contract signature needed by 5 pm (unread)","Acme: Invoice 1042 attached","Reminder: Renew domain","Reminder: Renew domain"))
W["Email triage"]["items"]+=C("Select Design Weekly","Select Product Digest","Select Maya Chen","Newsletters")+B("Apply")
W["Email composition"]=chrome("New Message - Gmail",F(("To","maya@example.com"),("Cc","lee@example.com"),("Subject","Project update"),("Message body","Hi Maya, the attached report is ready. Thanks, Sam")),B("Send","More send options","Schedule send","Attach files","Remove attachment report.pdf","Remove lee@example.com","Discard draft","More options"),L("Sent","Drafts","Inbox"),T("report.pdf attached","Maya wrote: Can you send the missing invoice and join us on Thursday?"))
W["Social messages"]=chrome("Messages / X",F("Search Direct Messages",("Message to Lee Park","Dear Lee, I shall review the launch copy this afternoon. Regards, Sam")),B("Send","Bookmark","Mute conversation","More"),L("Notifications","Messages","Home"),
  T("Lee Park: Can you review the launch copy today? (unread)","Design Group (12 people): lots of chatter (unread)","Ana Ruiz: Are you joining dinner on Friday? (unread, invitation)","Post by Mira: New painting finished"))
W["Video and audio"]=chrome("Buzz Knowledge - YouTube",F("Search"),B("Pause","Mute","Subtitles/closed captions","Settings","Picture in picture","Save to Watch later","Show transcript","Full screen"),L("Buzz Knowledge official channel","How voice works, 12 min","Streaming explained, 8 min","Playlist: Audio basics"),T("Chapter 2: Why latency matters. Short waits feel instant, long ones break trust.","Uploaded 2 days ago"))
W["Research"]=chrome("Voice latency study.pdf",H("Voice latency study"),L("First result: Voice interfaces primer","W3C accessibility guidelines","Second paper: Turn taking in speech"),F("Find in page"),B("Download","Print"),
  T("Page 3 of 9","Published 12 March 2025, updated 4 May 2026","Main claim: replies under 500 ms feel instant","Chart: satisfaction falls from 92 to 61 percent as delay grows from 0.3 to 2 seconds","Table 2 says 480 ms, the abstract says 510 ms","Open question: does this hold for older speakers?","The second paper used interviews, this one used a lab test with 40 people"))
W["Research"]["items"]+=H("Appendix · original text")+T(
  'In the margin, a reviewer quotes the authors as “Replies under 500 ms feel instant.”',
  'Page 4, paragraph 2 of the paper reads “Most replies under 500 ms felt immediate to listeners in this sample.”',
  "Participant log (latency, rating): A12 310 ms immediate, A13 390 ms too slow, A14 460 ms immediate, A15 530 ms immediate.")
W["Research"]["items"]+=H("References")+T("1. P. Rao (2025). Voice interfaces primer. Interaction 9, 102–112.", "2. J. Kim (2024). Turn taking in speech. Dialogues 21, 6–9.", "3. L. Zhao (2023). Perceived delay. Systems 3, 41–46.", "4. M. Dove (2025). Measuring interruption. Interfaces 7, 15–30.", "5. A. Shah (2022). Latency in speech. Talk 4, 1–12.")
W["Documents"]=chrome("Design notes - Google Docs",F(("Document body","Introduction. Flash is designed to be quick. Mistakes were made. Conclusion: speed wins."),"Comment"),B("Comment","Share","Resolve","Version history","Insert","Format","File","Export as PDF","Outline"),T("Page 1 of 4","Comment by you: check this number"))
W["Spreadsheets"]=chrome("Sales - Google Sheets",F(("Name box","A1"),("Formula bar","=SUM(B2:B5)/COUNT(B2:B5)")),B("Conditional formatting","Remove duplicates","Filter","Insert chart","Pivot table","Sort","Protect range","Freeze","File","Split text to columns"),
  T("Selected range A1:E5", "Row 1: Name | Amount | Date | Status | Email","Row 2: Ada Lovelace | 120 | 2026-01-04 | active | ada@example.com","Row 3: Lin Wu | -40 | 2026-02-11 | inactive | lin@example.com","Row 4: Sam Roe | 310 | 2026-02-20 | active | ada@example.com","Row 5: Ana Diaz |  | 2026-03-02 | active | ana@example.com","Formula cells: B6 =SUM(B2:B5)/COUNT(B2:B5), C9 =#REF!"))
W["Calendar and meetings"]={"app":"Calendar","title":today.strftime("Today, %d %B"),"items":B("New Event","Today","Delete","Join call","Mute microphone","Stop video","Share screen","Stop sharing","Invite people","Add video call")+F("Search","Event title")+T("10:00 Design review with Maya","10:15 Budget check, overlaps Design review","12:30 Lunch with Ana","15:00 Team sync, video call","15:00 Team sync (duplicate)","Tomorrow: free 09:00 to 11:00, 13:00 to 17:00","Now 09:40, Berlin time")}
W["Files and folders"]={"app":"Finder","title":"Documents","items":B("Back","Compress","View options","Sort","New Folder","Share")+F("Search")+[["row",x] for x in ["budget-2026.xlsx, 1.2 MB (selected)","Mars","report copy.docx","photo-1.png","photo-1 copy.png","archive.zip","Plan.pdf"]]+T("Downloads","Desktop","Trash")}
W["Files and folders"]["trash"]=["proposal copy.docx","old-build.log"]
W["Terminal"]={"app":"Terminal","title":"project - zsh","items":F(("Terminal input",""))+T("~/project % npm test","12 passed, 1 failed: pill resizes on small screens","Error: expected 34 but got 48 at tests/pill.test.js:21","exit status 1","~/project %")}
W["Claude Code projects"]={"app":"Terminal","title":"Mars - claude","items":F("Prompt")+T("Mars landing page project","Local working copy · index.html, site.css and visits.js · owner can edit · npm test runs local Node tests","Agent 1 proposal: lazy images","Agent 2 proposal: new hero","Agent 2 and 3 both change hero.css")}
W["GitHub and development"]=chrome("duggal1/flash - GitHub",F("Search or jump to"),L("duggal1/flash","Files changed","Pull requests","Issues","Actions","Releases","Code","#42 Streaming voice input","Issue #17 Pill flickers, label bug","v0.1.0 Latest"),B("New issue","Review changes","Reviewers","Assignees","Compare"),T("CI failed: windows build, missing dependency cmake","Files changed: agent.rs, brain.rs, README.md","API change: ask now takes several pictures","LICENSE: MIT","PR #41 Fix pill flicker · merged into main yesterday · closes #17"))
W["Design and creative work"]={"app":"Figma","title":"Landing - Figma","items":B("Align left","Text align center","Group selection","Duplicate","Export","Grid","Fill","Crop","Show layout guides","Comment")+F(("Corner radius","4"),("Fill","#3366FF"),("Item spacing","8"),("Layer name","Frame 1"),("W","1440"),("H","900"))+[["row",x] for x in ["Landing frame","Hero image","Logo","Headline","Sign up button"]]+T("Text #777777 on white, contrast 4.48")}
W["Design and creative work"]["items"] += T("Hero image description: an observatory on a ridge at dusk", "Below image · text layer · 12 pt") + F("Image caption")
W["Games and input"]=chrome("2048",H("2048"),B("New Game","Menu","Pause","Resume","Restart level"),T("Score 1280","Best 4096","Next: reach the 2048 tile","Board: 2 4 8 16 / 0 0 2 4 / 0 0 0 2 / 0 0 0 0","Join the tiles with the arrow keys"))
W["Accessibility and comfort"]={"app":"Settings Demo","title":"Sign up","items":F("Name","Email")+B("Continue","Cancel")+T("Step 1 of 3: enter your name","Choices: Basic, Plus, Pro","Approval number 4471")}
W["Corrections and recovery"]=chrome("Draft reply - Gmail",F(("Message body","Hi Mia, see you Monday.")),B("Send","Undo","Try again","Switch account"),L("First result","Second result","Version history"),T("Error: the search timed out","Signed in as sam@example.com, other account work@example.com","Contact: Mia Kowalczyk"))
W["Compound sessions"]={"app":"Notes","title":"Notes","items":F(("Note body","Meeting: ship Friday, budget open"))+B("New Note")+T("Task list")}
# Initial states for requests that refer to something already open, selected or running.
# Only screen data belongs here. Actions and verdicts are recorded separately.
paused = deepcopy(W["Video and audio"])
for item in paused["items"]:
    if item == ["button","Pause"]: item[1] = "Play"
folder = deepcopy(W["Files and folders"])
for item in folder["items"]:
    if item[0] == "row":
        item[1] = item[1].removesuffix(" (selected)")
        if item[1] == "Mars": item[1] = "Mars, folder (selected)"
job = {"app":"Terminal","title":"project - zsh","items":T("~/project % tail -f build.log","one","two","three","Foreground process: tail -f build.log")+F("Terminal input")}
mail = deepcopy(W["Email triage"])
for item in mail["items"]:
    if item == ["checkbox","Select Maya Chen"]: item[1] += " (checked)"
reports = deepcopy(W["Compound sessions"])
reports["items"] += T("April report: 180 visits, 24 signups, 5 returns",
                      "May report: 220 visits, 20 signups, 8 returns")
W["_initial"] = {"176":mail, "227":paused, "331":folder, "353":job, "492":reports, "493":W["Games and input"]}
print(json.dumps(W))

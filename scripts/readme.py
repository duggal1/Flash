"""Rebuild the GitHub illustrations with Python 3 and the bundled Flash artwork."""
from html import escape
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/art"
INK, GRAY, PINK = "#211f24", "#65616b", "#fa428d"
parts = []


def start(title, height):
    parts.clear()
    parts.append(f'''<svg xmlns="http://www.w3.org/2000/svg" width="1040" height="{height}" viewBox="0 0 1040 {height}" role="img">
<title>{escape(title)}</title>
<defs>
  <linearGradient id="paper" x2="1" y2="1"><stop stop-color="#f6f6f8"/><stop offset="1" stop-color="#ebe9ee"/></linearGradient>
  <radialGradient id="light"><stop stop-color="#ffacd0" stop-opacity=".53"/><stop offset="1" stop-color="#ffdaea" stop-opacity="0"/></radialGradient>
  <linearGradient id="glass" x2=".4" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#ffffff" stop-opacity=".69"/></linearGradient>
  <clipPath id="edge"><rect width="1040" height="{height}" rx="32"/></clipPath>
</defs>
<g clip-path="url(#edge)" font-family="Helvetica Neue,Arial,sans-serif">''')
    box(0, 0, 1040, height, 0, "url(#paper)")


def save(name):
    svg = "\n".join(parts + ["</g></svg>\n"])
    ElementTree.fromstring(svg)
    OUT.mkdir(exist_ok=True)
    (OUT / f"{name}.svg").write_text(svg, encoding="utf-8")


def box(x, y, w, h, radius=20, fill="#fff", stroke="none"):
    parts.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" fill="{fill}" stroke="{stroke}"/>')


def label(x, y, words, size=19, color=INK, weight=400, anchor="start"):
    parts.append(f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" text-anchor="{anchor}" fill="{color}">{escape(words)}</text>')


def line(d, color="#aca8b2", width=2):
    parts.append(f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>')


def asset(name, x, y, width, units):
    raw = (ROOT / "public" / f"{name}.svg").read_text()
    content = raw.split(">", 1)[1].split("</svg>")[0].replace("<title>Flash</title>", "")
    parts.append(f'<g transform="translate({x} {y}) scale({width / units})">{content}</g>')


def preview():
    start("Flash listening, two task cards and a detail of the settings window", 554)
    parts.append('<ellipse cx="290" cy="286" rx="476" ry="414" fill="url(#light)"/>')
    # The settings detail crops the lower permission rows at the edge of the canvas.
    box(554, 54, 422, 740, 36, "url(#glass)", "#fff")
    for i, fill in enumerate(["#ff6058", "#ffc12f", "#28c941"]):
        box(578 + i*21, 78, 13, 13, 7, fill)
    box(574, 118, 382, 206, 22, "#fff")
    for i, (name, choice, width) in enumerate([
        ("Planner", "Auto · Claude first", 195), ("Theme", "Flash pink", 150),
        ("Personality", "Friendly", 126), ("Voice", "Zoey", 108)
    ]):
        y = [154, 202, 250, 472][i]
        if i == 3:
            box(574, 335, 382, 226, 22, "#fff")
        label(594, y, name, 17)
        box(937-width, y-24, width, 34, 17, "#f4f3f6")
        if i == 1:
            box(801, y-13, 15, 15, 8, PINK)
        label(937-width+(39 if i == 1 else 15), y-1, choice, 16)
        line(f"M913 {y-9}l5 5 5-5", GRAY, 1.6)
    label(594, 297, "Keep replies short. Use Chrome.", 16, GRAY)
    for y, name in [(375, "Listen on launch"), (424, "Speak replies")]:
        label(594, y, name, 17)
        box(892, y-20, 45, 26, 13, PINK)
        box(913, y-18, 22, 22, 11)
    label(594, 522, "Sensitivity", 17)
    box(747, 513, 188, 5, 3, "#edecef")
    box(747, 513, 132, 5, 3, PINK)
    box(868, 505, 21, 21, 11, "#fff", "#e5e1e6")
    box(76, 104, 388, 74, 37, "url(#glass)", "#fff")
    asset("logo", 94, 121, 40, 24)
    label(149, 148, "Open Google Calendar", 21, INK, 600)
    box(416, 133, 16, 16, 4, INK)
    for y, title, status in [(194, "Open Google Calendar", "Opening Calendar"), (321, "Open Gmail", "Opening Gmail")]:
        box(76, y, 388, 113, 28, "url(#glass)", "#fff")
        box(100, y+24, 9, 9, 5, PINK)
        label(119, y+34, title, 16, GRAY)
        label(100, y+79, status, 24, INK, 600)
        box(425, y+23, 12, 12, 3, INK)
    asset("cursor", 383, 392, 62, 50)
    save("preview")


def architecture():
    start("How a request moves between the Mac, an optional planner and the desktop", 474)
    label(40, 52, "On your Mac", 23, INK, 600)
    label(997, 51, "Swift  /  Rust  /  Tauri", 17, GRAY, anchor="end")
    for x, name, detail in [(40, "Hear", "Nemotron ASR"), (286, "Route", "Rust task engine"),
                            (532, "Act and check", "macOS Accessibility"), (778, "Speak", "Phonon 31M")]:
        box(x, 90, 222, 174, 24)
        label(x+20, 194, name, 22, INK, 600)
        label(x+20, 228, detail, 17, GRAY)
        if x != 778:
            line(f"M{x+222} 177h20m-6-6 6 6-6 6")
    for i, h in enumerate([8, 19, 32, 15, 24, 10]):
        line(f"M{64+i*6} {134-h/2}v{h}", PINK, 3)
    asset("logo", 303, 112, 43, 24)
    asset("cursor", 542, 108, 51, 50)
    line("M801 129h7l10-9v28l-10-9h-7z M825 126q8 8 0 16 M831 120q14 14 0 28", PINK, 2.6)
    line("M397 264V336m-6-6 6 6 6-6 M643 340V268m-6 6 6-6 6 6", "#b52060")
    label(520, 308, "Free-form requests", 17, "#952053", 500, "middle")
    box(40, 340, 960, 100, 24, "#26242a")
    label(66, 382, "Claude Code or Codex", 22, "#ffffff", 600)
    label(66, 411, "Remote planning", 17, "#d6d2db")
    label(425, 382, "Receives the request and relevant context.", 19, "#fff")
    label(425, 411, "Returns the next action for Flash to carry out.", 18, "#d6d2db")
    save("architecture")


def latency():
    start("Median dispatch for open Safari in a simulated desktop test, in milliseconds", 262)
    label(40, 50, "“Open Safari”", 25, INK, 600)
    label(1000, 49, "Median dispatch time", 18, GRAY, anchor="end")
    for i, (name, ms, fill) in enumerate([("Scripted planner", 3.396, "#77727c"), ("Local command", 0.263, PINK)]):
        y = 100 + i*56
        label(40, y+7, name)
        box(245, y-10, round(580*ms/3.396), 20, 10, fill)
        label(1000, y+7, f"{ms:.3f} ms", 20, INK, 600, "end")
    label(40, 225, "M1  ·  25 typed requests per version  ·  Simulated desktop  ·  Excludes speech, network and app startup", 17, GRAY)
    save("dispatch")


if __name__ == "__main__":
    preview()
    architecture()
    latency()

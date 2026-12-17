# /// script
# dependencies = ["fonttools", "brotli"]
# ///
"""Run uv run scripts/readme.py. Coordinates follow the 400 × 720 React preview."""
from pathlib import Path
from xml.etree import ElementTree
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.varLib.instancer import instantiateVariableFont

root = Path(__file__).resolve().parents[1]
font = TTFont(root / "node_modules/@fontsource-variable/instrument-sans/files/instrument-sans-latin-wght-normal.woff2")
font = instantiateVariableFont(font, {"wght": 450})
glyphs = font.getGlyphSet()
cmap = font.getBestCmap()
ink = "#111113"
muted = "#59555e"
parts = []
add = parts.append


def text(x, y, value, size=17, center=False, color=ink, spacing=-.03):
    scale = size / font["head"].unitsPerEm
    names = [cmap[ord(c)] for c in value]
    widths = [(glyphs[n].width * scale + (spacing if n != "space" else .035) * size) for n in names]
    if center:
        x -= sum(widths) / 2
    add(f'<g fill="{color}" aria-label="{value}">')
    for name, width in zip(names, widths):
        pen = SVGPathPen(glyphs, ntos=lambda v: str(round(v, 2)))
        glyphs[name].draw(pen)
        if pen.getCommands():
            add(f'<path transform="translate({x:.2f} {y}) scale({scale:.7f} -{scale:.7f})" d="{pen.getCommands()}"/>')
        x += width
    add('</g>')


def box(x, y, w, h, r, fill, edge="none"):
    add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{edge}"/>')


def start(title, height):
    parts.clear()
    add(f'<svg xmlns="http://www.w3.org/2000/svg" width="960" height="{height}" viewBox="0 0 960 {height}" role="img"><title>{title}</title>')
    add('''<defs>
<linearGradient id="liquid" x2="0" y2="1"><stop stop-color="#ffd4e6"/><stop offset=".14" stop-color="#ff96c1"/><stop offset=".54" stop-color="#fa428d"/><stop offset="1" stop-color="#bd155b"/></linearGradient>
<linearGradient id="button" x2="0" y2="1"><stop stop-color="#ffffff" stop-opacity=".8"/><stop offset=".12" stop-color="#fff" stop-opacity=".44"/><stop offset=".89" stop-color="#eee9f0" stop-opacity=".48"/><stop offset="1" stop-color="#c5b7c2" stop-opacity=".4"/></linearGradient>
<radialGradient id="orb" cx=".42" cy=".21" r=".83"><stop stop-color="#fff"/><stop offset=".62" stop-color="#fff3f8"/><stop offset=".84" stop-color="#ffc7df"/><stop offset=".96" stop-color="#fb71ac"/><stop offset="1" stop-color="#df4388"/></radialGradient>
<radialGradient id="pool"><stop stop-color="#ff73b2"/><stop offset="1" stop-color="#ff9cc4" stop-opacity="0"/></radialGradient>
<radialGradient id="shine"><stop stop-color="white"/><stop offset="1" stop-color="white" stop-opacity="0"/></radialGradient>
<linearGradient id="dark" x2="0" y2="1"><stop stop-color="#656568"/><stop offset=".18" stop-color="#1b1b1e"/><stop offset="1" stop-color="#09090a"/></linearGradient>
<clipPath id="window"><rect width="400" height="720" rx="34"/></clipPath>
</defs>''')
    box(0, 0, 960, height, 28, "#f1f0f4")


def save(name):
    svg = '\n'.join(parts + ['</svg>\n'])
    ElementTree.fromstring(svg)
    (root / "docs/art" / f"{name}.svg").write_text(svg)


def light(x, y, w, h, opacity, kind="pool"):
    add(f'<ellipse cx="{x}" cy="{y}" rx="{w}" ry="{h}" opacity="{opacity}" fill="url(#{kind})"/>')


def window(x, setup):
    add(f'<g transform="translate({x} 52)"><g clip-path="url(#window)">')
    box(0, 0, 400, 720, 34, "#fefcfe" if setup else "#faf8fc")
    if not setup:
        light(48, 0, 232, 180, .32)
        light(414, 168, 190, 200, .29)
        light(0, 642, 158, 175, .24)
    light(260, 754, 315, 221, .71)
    light(288, 717, 135, 48, .92, "shine")
    light(138, 0, 259, 59, 1, "shine")
    add('</g>')
    box(0, 0, 400, 720, 34, "none", "#fff")
    for i, c in enumerate(["#ff6058", "#ffbd44", "#28c840"]):
        box(20+i*20, 24, 12, 12, 6, c)


def control(x, y, w, title, dropdown=False):
    h = 32 if dropdown else 36
    box(x, y, w, h, 12 if dropdown else 18, "#17152316")
    box(x, y, w, h, 12 if dropdown else 18, "url(#button)")
    if dropdown:
        if title == "Flash pink":
            box(x+12, y+9, 14, 14, 7, "url(#liquid)")
            light(x+17, y+13, 5, 5, .9, "shine")
        text(x+(34 if title == "Flash pink" else 12), y+21, title, 15, spacing=-.014)
        add(f'<path d="M{x+w-21} {y+14}l4 4 4-4" stroke="#555" stroke-width="1.6" fill="none"/>')
    else:
        text(x+w/2, y+23, title, 15, True)


def preview():
    start("Flash setup and settings in the Flash pink theme", 824)
    window(56, True)
    light(200, 326, 107, 44, .32)
    box(116, 168, 168, 168, 83, "url(#orb)", "#fff")
    light(184, 189, 63, 19, 1, "shine")
    light(224, 323, 46, 10, .94, "shine")
    logo = (root / "public/logo.svg").read_text().split("</title>")[1].split("</svg>")[0]
    add(f'<g transform="translate(161 213) scale(3.25)">{logo}</g>')
    text(200, 396, "Talk to your Mac", 36, True, spacing=-.055)
    text(200, 430, "Say what you want done. It happens.", 17, True, "#403e43", -.025)
    box(133, 476, 134, 50, 25, "url(#dark)")
    text(200, 507, "Continue", 18, True, "#fff")
    add('</g>')
    window(504, False)
    for y, items in [(78, ["Planner", "Theme", "Personality"]),
                     (261, ["Listen on launch", "Speak replies", "Voice", "Sensitivity"]),
                     (431, ["Microphone", "App control", "Screen", "Everything else", "Memory", "Code folder"])]:
        for i, name in enumerate(items):
            text(26, y+6+i*39, name)
    for i, choice in enumerate(["Auto · Claude first", "Flash pink", "Friendly"]):
        control(206, 62+i*39, 168, choice, True)
    box(26, 177, 348, 58, 14, "#11111315")
    text(38, 200, "Your instructions: call me Sam, keep it short,", 14, False, muted, -.01)
    text(38, 219, "always use Chrome…", 14, False, muted, -.01)
    for y in [245, 284]:
        box(318, y, 56, 32, 16, "url(#liquid)")
        box(345, y+3, 26, 26, 13, "#fffafa")
    control(166, 323, 112, "Zoey", True)
    control(286, 321, 88, "Preview")
    box(206, 363, 168, 30, 15, "#1111131a")
    box(206, 363, 127, 30, 15, "url(#liquid)")
    box(306, 366, 24, 24, 12, "#fffafa")
    for i in range(4):
        control(303, 413+i*39, 71, "Allow")
    control(155, 569, 81, "History")
    control(303, 569, 71, "Open")
    control(289, 608, 85, "Choose")
    text(343, 684, "Quit", 15, True)
    add('</g>')
    save("preview")


def architecture():
    start("Local speech, command routing, desktop control and optional remote planning", 404)
    box(24, 24, 912, 205, 24, "#fff")
    text(52, 67, "On your Mac", 24)
    for i, (title, detail) in enumerate([("Listen", "Nemotron ASR"), ("Route", "Rust engine"),
                                        ("Act", "Accessibility"), ("Reply", "Phonon 31M")]):
        x = 139 + 226*i
        text(x, 144, title, 28, True, spacing=-.045)
        text(x, 178, detail, 18, True, muted)
        if i < 3:
            add(f'<path d="M{x+82} 137h62m-8-8 8 8-8 8" fill="none" stroke="#b5afb9" stroke-width="2"/>')
    box(222, 289, 516, 91, 24, "#ffdeed")
    text(480, 326, "Claude Code or Codex", 24, True)
    text(480, 356, "Remote planning for free-form requests", 18, True, muted)
    add('<path d="M365 201v84m-7-7 7 7 7-7 M591 289v-84m-7 7 7-7 7 7" fill="none" stroke="#d62170" stroke-width="2"/>')
    save("architecture")


def dispatch():
    start("Median command dispatch in a simulated desktop test", 210)
    for i, (name, ms) in enumerate([("Scripted planner", 3.396), ("Local route", .263)]):
        y = 56+i*55
        text(34, y+7, name, 20)
        box(226, y-9, 538, 18, 9, "#e3e0e6")
        box(226, y-9, round(538*ms/3.396), 18, 9, "url(#liquid)" if i else "#85818a")
        text(855, y+7, f"{ms:.3f} ms", 21, True)
    text(34, 177, "Median dispatch  ·  25 typed requests per route  ·  Apple M1  ·  Simulated desktop", 18, False, muted)
    save("dispatch")


if __name__ == "__main__":
    preview()
    architecture()
    dispatch()

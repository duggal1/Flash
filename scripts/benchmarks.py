"""Render the first-attempt scorecard with the Python standard library."""

import csv
import math
from pathlib import Path
from xml.etree import ElementTree as ET

docs = Path(__file__).resolve().parents[1] / "docs"
with (docs / "reports/acceptance-300-first.csv").open(newline="") as f:
    rows = list(csv.DictReader(f))
assert [r["case"] for r in rows] == [f"F{i:03}" for i in range(1, 301)]
assert {r["result"] for r in rows} == {"PASS", "FAIL"}
ink, muted, accent = "#211d24", "#635e67", "#ff388c"
svg = ET.Element(
    "svg",
    xmlns="http://www.w3.org/2000/svg",
    width="960",
    height="452",
    viewBox="0 0 960 452",
    role="img",
)
ET.SubElement(svg, "title").text = "Flash · Headless browser benchmarks"
ET.SubElement(
    svg, "desc"
).text = "First attempts in case order, 50 per row. Pink squares mark failures. Times start after speech recognition."


def rect(x, y, w, h, color, r=3):
    ET.SubElement(
        svg,
        "rect",
        x=str(x),
        y=str(y),
        width=str(w),
        height=str(h),
        rx=str(r),
        fill=color,
    )


def label(x, y, value, size=19, color=ink, weight=400, align="start"):
    attrs = {
        "font-family": "Helvetica Neue, Arial, sans-serif",
        "font-size": str(size),
        "font-weight": str(weight),
        "text-anchor": align,
    }
    ET.SubElement(svg, "text", x=str(x), y=str(y), fill=color, **attrs).text = value


def latency(group, field, q):
    times = sorted(int(r[field]) for r in group)
    return f"{times[math.ceil(q * len(times)) - 1] / 1000:.2f} s"


def wins(group):
    return sum(r["result"] == "PASS" for r in group)


rect(0, 0, 960, 452, "#f6f5f7", 24)
rect(5, 5, 950, 442, "white", 20)
label(36, 50, "Browser tasks", 25, weight=600)
label(924, 49, "First attempt   /   300 cases", 17, muted, align="end")
label(32, 130, f"{wins(rows) / len(rows):.0%}", 74, weight=600)
label(36, 164, "Task success", 18, muted)
for i, row in enumerate(rows):
    rect(
        228 + 14 * (i % 50),
        76 + 15 * (i // 50),
        11,
        11,
        ink if row["result"] == "PASS" else accent,
        2,
    )
for x, color, count, title in [
    (228, ink, wins(rows), "passed"),
    (375, accent, len(rows) - wins(rows), "failed"),
]:
    rect(x, 182, 11, 11, color, 2)
    label(x + 20, 194, f"{count} {title}", 17, muted)
label(924, 194, "One square per task", 16, muted, align="end")
rect(20, 220, 920, 44, "#f6f5f7", 10)
xs = [36, 405, 550, 737, 924]


def line(y, values, header=False, bold=False):
    for i, (x, value) in enumerate(zip(xs, values, strict=True)):
        label(
            x,
            y,
            value,
            17 if header else 20,
            muted if header else ink,
            600 if bold else 400,
            "end" if i else "start",
        )


line(248, ["Task group", "Passed", "Success", "Median", "95th percentile"], header=True)
for i, (name, group) in enumerate(
    [
        ("Fundamentals", rows[:50]),
        ("Multi-stage workflows", rows[50:]),
        ("All tasks", rows),
    ]
):
    if i == 2:
        rect(36, 373, 888, 1, "#eae8ec", 0)
    line(
        301 + i * 54,
        [
            name,
            f"{wins(group)} / {len(group)}",
            f"{wins(group) / len(group):.1%}",
            latency(group, "elapsed_ms", 0.5),
            latency(group, "elapsed_ms", 0.95),
        ],
        bold=i == 2,
    )
ET.indent(svg)
(docs / "art/benchmarks.svg").write_text(ET.tostring(svg, encoding="unicode") + "\n")

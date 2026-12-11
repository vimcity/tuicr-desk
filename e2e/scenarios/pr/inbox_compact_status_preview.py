#!/usr/bin/env python3
# Covers requested dashboard polish: colored branch/status icons, requested reviewers, and optional preview.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--theme", "catppuccin-frappe", "--refresh-seconds", "0", cols=160, rows=42)
    tui.wait_for("3 shown")
    tui.check("", "rows need a dedicated branch icon instead of an appended metadata sentence")
    tui.check("Reviewers", "preview must name requested reviewers")
    tui.check("@bob", "requested user missing")
    tui.check("@platform/reviewers", "requested team missing")
    tui.keys("p").wait_gone("CHANGES")
    for status in ("review !", "checks ✓", "2 reviewers", "1 thread"):
        tui.check(status, f"compact row lost status with preview hidden: {status}")
    tui.check("fix/drafts", "branch missing with preview hidden")
    tui.check("main", "base branch missing with preview hidden")
    print("COMPACT ROW SNAPSHOT\n" + tui.screen(colors=True))
    tui.keys("p").wait_for("CHANGES")
    print("PREVIEW SNAPSHOT\n" + tui.screen(colors=True))
    tui.keys("d").wait_for("Reviewers")
    tui.check("@bob", "expanded preview lost requested reviewers")
    tui.keys("Escape").resize(80, 24).wait_for("Pull requests")
    tui.check("checks ✓", "narrow layout lost checks")
    tui.keys("q").wait_exit()

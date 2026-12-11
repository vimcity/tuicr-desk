#!/usr/bin/env python3
# Covers Prdesk detail polish: shared semantic formatting in the sidebar and expanded, scrollable details.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--theme", "catppuccin-frappe", "--refresh-seconds", "0", cols=160, rows=42)
    tui.wait_for("3 shown").wait_for("CHANGES")
    for section in ("STATUS", "ACTIVITY", "LABELS", "DESCRIPTION", "REVISION"):
        tui.check(section, f"details lack the {section} section")
    tui.check("✓ checks passed", "checks need a readable semantic status marker")
    tui.check("! review required", "pending review needs a readable semantic status marker")
    tui.check(r"\+142", "details lost additions")
    tui.check("-27", "details lost deletions")
    tui.resize(80, 24).wait_for("Pull requests").keys("d").wait_for("CHANGES")
    tui.check("fix/drafts", "expanded details lost the head branch")
    tui.check("main", "expanded details lost the base branch")
    tui.keys("PageDown").wait_for("DESCRIPTION").wait_for("REVISION")
    tui.keys("PageUp").wait_for("CHANGES").wait_for("ACTIVITY")
    tui.keys("Escape").wait_for("Pull requests").keys("q").wait_exit()

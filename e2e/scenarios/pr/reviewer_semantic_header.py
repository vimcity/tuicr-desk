#!/usr/bin/env python3
# Covers requested reviewer polish: one PR heading, colored metadata/checks, and Markdown emphasis.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.pr_open()
    tui.wait_for("More description text here")
    tui.check(" Checks", "PR checks need a dedicated, themed section rather than plain appended text")
    tui.check("", "PR branches need a dedicated styled row")
    tui.check("Requested: @bob", "requested reviewer details were lost")
    tui.check("Approved: @carol", "review approvals were lost")
    assert "PR #1 Status" not in tui.screen(), "PR heading is duplicated by the status section"
    print("REVIEWER SNAPSHOT\n" + tui.screen(colors=True))
    tui.keys("r").wait_for("═══ ✓ PR #1").wait_gone("More description text here")
    tui.keys("r").wait_for("More description text here")
    tui.quit()

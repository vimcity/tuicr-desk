#!/usr/bin/env python3
# Covers Prdesk replacement: a failed reviewer open keeps the queue and surfaces its actual failure, not only exit code.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--refresh-seconds", "0", env={"E2E_HEAD_MODE": "every"})
    tui.wait_for("3 shown").keys("Enter").wait_for("Reviewer")
    tui.wait_for("changed while it was being loaded; try again")
    tui.check("3 shown", "failed review open discarded the queue")
    assert tui.forge_count('"pr", "diff"') == 2, "review opening retried beyond the existing single head-change retry"
    assert tui.posts() == []
    tui.keys("q").wait_exit()

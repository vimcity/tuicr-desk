#!/usr/bin/env python3
# Covers fork feedback: Markdown tables render as structured rows, not source delimiters.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.pr_open(variant="table_preview")
    tui.wait_for("Pending").settle()
    tui.check("│ Name", "table has no rendered cell borders")
    tui.check("│ Alpha", "table lost styled cell content")
    tui.reject(r"\*\*Alpha\*\*|:---|---:")
    tui.resize(75, 42).wait_for("Pending")
    tui.quit()

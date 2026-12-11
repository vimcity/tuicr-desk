#!/usr/bin/env python3
# Ctrl-D/Ctrl-U scroll the expanded details by a half page instead of hitting the
# plain `d` toggle: Ctrl-D used to arrive as Char('d') and close the details.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--refresh-seconds", "0", cols=100, rows=24)
    tui.wait_for("3 shown")
    tui.keys("d").wait_for("CHANGES")
    # The details overflow at 24 rows: LABELS/DESCRIPTION sit below the fold.
    tui.reject("DESCRIPTION")
    tui.keys("C-d")
    tui.wait_for("DESCRIPTION", timeout=2)
    tui.reject("Pull requests", window=0.5)
    tui.keys("C-u")
    tui.wait_for("CHANGES", timeout=2)
    # Plain d still toggles the details.
    tui.keys("d").wait_for("Pull requests")
    tui.keys("d").wait_for("CHANGES")
    # With details open the first q closes them; the second quits.
    tui.keys("q").wait_for("Pull requests").keys("q").wait_exit()

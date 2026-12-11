#!/usr/bin/env python3
# The inbox persists its last successful rows to a per-host disk cache and shows
# them immediately on the next start, even when the refresh request fails.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--host", "ghe.example.com", "--refresh-seconds", "0")
    tui.wait_for("3 shown").wait_for("Preserve draft comments")
    tui.keys("q").wait_exit()
    fail = s.dir / "fail-inbox"
    fail.touch()
    tui = s.start(
        "inbox",
        "--host",
        "ghe.example.com",
        "--refresh-seconds",
        "0",
        env={"E2E_INBOX_FAIL_FILE": str(fail)},
        keep=True,
    )
    tui.wait_for("Preserve draft comments", timeout=5)
    tui.check("3 shown", "cached rows did not render on the failed start")
    tui.wait_for("simulated inbox request failure")
    tui.keys("q").wait_exit()

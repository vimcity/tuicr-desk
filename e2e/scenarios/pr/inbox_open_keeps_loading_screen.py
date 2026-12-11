#!/usr/bin/env python3
# Covers dashboard handoff: keep the loading screen visible instead of exposing the shell during PR fetch.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    hold = s.dir / "handoff-hold"
    hold.mkdir(parents=True)
    (hold / "gate").touch()
    tui = s.start("inbox", "--refresh-seconds", "0", env={"E2E_HOLD_DIR": str(hold)})
    tui.wait_for("3 shown").keys("Enter")
    tui.wait_forge_log('"note": "HELD', count=1, notes=True)
    tui.check("Opening platform/api#1", "PR loading exposed the shell instead of keeping the dashboard visible")
    (hold / "release").touch()
    tui.wait_for("PR Mode").wait_for("Add greeting")
    tui.cmd("q").wait_for("3 shown")
    assert tui.posts() == []
    tui.keys("q").wait_exit()

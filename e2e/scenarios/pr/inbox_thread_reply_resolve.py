#!/usr/bin/env python3
# Covers Prdesk replacement: read existing threads, confirm reply, resolve/reopen and retain the parent inbox.
from e2e.tui import Call

from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    assert "inbox" in s.cli("--help"), "missing the cross-repository inbox entry point"
    tui = s.start("inbox", "--refresh-seconds", "0", env={"E2E_VARIANT": "threads_and_commits"})
    tui.wait_for("3 shown").keys("t").wait_for("remote open thread: please reword")
    tui.keys("r").wait_for("Reply:").type("Thanks, fixed the retry path.").keys("Enter").wait_for(
        "Confirm thread action"
    )
    tui.keys("n").wait_gone("Confirm thread action")

    def mutations(c: Call) -> bool:
        return isinstance(c.get("body"), dict) and "mutation PrdeskThreadWrite" in c["body"].get("query", "")

    assert not tui.forge_calls(where=mutations), "canceling a reply sent it"
    tui.keys("r").wait_for("Reply:").type("Thanks, fixed the retry path.").keys("Enter").wait_for(
        "Confirm thread action"
    )
    tui.keys("y").wait_for("@reviewer").wait_for("Thanks, fixed the retry path.")
    tui.keys("x").wait_for("Resolve thread").keys("y").wait_for(r"README.md:2 · resolved")
    tui.keys("x").wait_for("Reopen thread").keys("y").wait_for(r"README.md:2 · open")
    calls = tui.forge_calls(where=mutations)
    assert len(calls) == 3, "thread actions were lost or retried"
    assert calls[0]["body"]["variables"]["body"] == "Thanks, fixed the retry path."
    tui.keys("Escape").wait_gone("Threads ·").wait_for("Pull requests").keys("q").wait_exit()

#!/usr/bin/env python3
# Covers Prdesk replacement: confirmation, pinned target, fresh-head refusal and guarded merge/update payloads.
from e2e.tui import Call

from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    assert "inbox" in s.cli("--help"), "missing the cross-repository inbox entry point"
    moved = s.dir / "head-moved"
    tui = s.start(
        "inbox", "--host", "ghe.example.com", "--refresh-seconds", "0", env={"E2E_INBOX_MOVE_HEAD_FILE": str(moved)}
    )
    tui.wait_for("3 shown").keys("m").wait_for("Confirm GitHub action").wait_for("Squash merge")
    tui.keys("n").wait_gone("Confirm GitHub action")

    def writes(c: Call) -> bool:
        return c["method"] in ("PUT", "PATCH")

    assert not tui.forge_calls(where=writes), "canceling confirmation wrote to GitHub"
    moved.touch()
    tui.keys("x").wait_for("Confirm GitHub action").keys("y").wait_for("PR changed since")
    assert not tui.forge_calls(where=writes), "stale-head action was sent"
    moved.unlink()
    tui.keys("m").wait_for("Confirm GitHub action").keys("2").wait_for("Merge commit").keys("y").wait_for(
        "platform/api#1: merged"
    )
    tui.wait_gone("fetching")
    calls = tui.forge_calls(where=writes)
    assert len(calls) == 1
    assert calls[0]["body"] == {"sha": "2" * 40, "merge_method": "merge"}
    assert "repos/platform/api/pulls/1/merge" in calls[0]["argv"]
    assert "ghe.example.com" in calls[0]["argv"]
    tui.keys("u").wait_for("Confirm GitHub action").keys("y").wait_for("branch update requested").wait_gone("fetching")
    assert tui.forge_calls(where=writes)[1]["body"] == {"expected_head_sha": "2" * 40}
    tui.keys("q").wait_exit()

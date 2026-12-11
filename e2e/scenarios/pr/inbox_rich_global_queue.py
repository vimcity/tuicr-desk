#!/usr/bin/env python3
# Covers Prdesk replacement: global metadata-rich inbox, filtering and review round-trip without a checkout.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    assert "inbox" in s.cli("--help"), "missing the cross-repository inbox entry point"
    tui = s.start("inbox", "--host", "ghe.example.com", cols=160, rows=42)
    tui.wait_for("Prdesk").wait_for("Preserve draft comments").wait_for("platform/api#1")
    tui.check(r"\+142", "inbox must show additions")
    tui.check(r"-27", "inbox must show deletions")
    tui.check("alice", "inbox must show the creator")
    tui.check("fix/drafts", "inbox must show the head branch")
    tui.check("main", "inbox must show the base branch")
    tui.check("bug", "inbox must show labels")
    tui.check("checks passed", "inbox must show check status")
    calls = tui.forge_calls(where=lambda c: c["argv"][:2] == ["api", "graphql"])
    assert calls and all("ghe.example.com" in c["argv"] for c in calls), "inbox lost the explicit enterprise host"
    tui.keys("/", "retry", "Enter").wait_for("1 shown")
    tui.check("Avoid ambiguous retries", "local filtering lost the matching PR")
    tui.keys("Escape").wait_for("3 shown")
    tui.keys("j").wait_for("octo/demo#1")
    tui.keys("Enter").wait_for("PR Mode").wait_for("Add greeting")
    tui.cmd("q").wait_for("Prdesk").wait_for("octo/demo#1")
    tui.keys("B").wait_for("Opened octo/demo#1 in browser")
    browser = tui.forge_calls(where=lambda c: c["argv"][:2] == ["pr", "view"] and "--web" in c["argv"])
    assert browser and "https://ghe.example.com/octo/demo/pull/1" in browser[-1]["argv"]
    tui.keys("q").wait_exit()

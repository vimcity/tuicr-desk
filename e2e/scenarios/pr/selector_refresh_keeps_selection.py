#!/usr/bin/env python3
# Covers explicit Prdesk queue refresh: :prs! and R fetch fresh rows while preserving filter and selected PR.
from e2e import Scenario, Tui, repos, scenario


def list_calls(tui: Tui) -> int:
    return len(tui.forge_calls(where=lambda c: c["argv"][:2] == ["pr", "list"]))


@scenario
def main(s: Scenario) -> None:
    repo = repos.pr_repo(s.dir / "repo")
    tui = s.start("tui", cwd=repo, env={"E2E_VARIANT": "second_pr"})
    tui.wait_for("Pull Requests").keys("Tab").wait_for("2 loaded")
    tui.keys("/", "alice", "Enter", "j").wait_for(r"▸ #2\s")
    assert list_calls(tui) == 1
    tui.cmd("prs!").wait_for("PR list refreshed").settle()
    tui.expect("/alice").expect(r"▸ #2\s")
    assert list_calls(tui) == 2, ":prs! must make a fresh list request"
    tui.keys("R").wait_forge_log('"pr", "list"', count=3)
    tui.wait_for("PR list refreshed").settle()
    tui.expect("/alice").expect(r"▸ #2\s")
    assert list_calls(tui) == 3, "R must make a fresh list request"
    tui.quit()

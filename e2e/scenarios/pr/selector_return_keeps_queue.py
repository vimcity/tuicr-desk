#!/usr/bin/env python3
# Covers Prdesk queue continuity: :prs returns to the filtered, selected queue without fetching it again.
from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.pr_repo(s.dir / "repo")
    tui = s.start("tui", cwd=repo, env={"E2E_VARIANT": "second_pr"})
    tui.wait_for("Pull Requests").keys("Tab").wait_for("2 loaded")
    tui.keys("/", "alice", "Enter", "j").wait_for(r"▸ #2\s")
    tui.keys("Enter").wait_for("octo/demo#2").wait_for(r"other\.rs")
    before = len(tui.forge_calls(where=lambda c: c["argv"][:2] == ["pr", "list"]))
    tui.cmd("prs").wait_for("2 loaded").settle()
    tui.check("/alice", "returning from review discarded the PR queue filter")
    tui.check(r"▸ #2\s", "returning from review discarded the selected PR")
    after = len(tui.forge_calls(where=lambda c: c["argv"][:2] == ["pr", "list"]))
    assert after == before, "returning to the loaded PR queue fetched it again"
    tui.keys("Escape").wait_for("octo/demo#2")
    tui.cmd("prs").wait_for(r"▸ #2\s").expect("/alice")
    assert len(tui.forge_calls(where=lambda c: c["argv"][:2] == ["pr", "list"])) == before
    tui.quit()

#!/usr/bin/env python3
# Covers upstream keymap integration: Prdesk queue refresh remains a configurable action after merging upstream.
from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.pr_repo(s.dir / "repo")
    repos.write(s.dir / "config" / "tuicr" / "config.toml", '[keys.targets]\n"R" = "none"\n"f" = "refresh-pr-list"\n')
    tui = s.start("tui", cwd=repo, keep=True, env={"E2E_VARIANT": "second_pr"})
    tui.wait_for("Pull Requests").keys("Tab").wait_for("2 loaded")
    tui.keys("/", "alice", "Enter", "j").wait_for(r"▸ #2\s")
    before = tui.forge_count('"pr", "list"')
    tui.keys("R").settle()
    assert tui.forge_count('"pr", "list"') == before, "the disabled default refresh key still fetched"
    tui.keys("f").wait_for("PR list refreshed")
    tui.check("/alice", "rebound refresh lost the queue filter")
    tui.check(r"▸ #2\s", "rebound refresh lost the selected PR")
    assert tui.forge_count('"pr", "list"') == before + 1, "rebound refresh must fetch exactly once"
    tui.quit()

#!/usr/bin/env python3
# Bare `tuicr` (no subcommand, no review flags) opens the inbox dashboard,
# not the local review TUI. Local review stays explicit via `tuicr tui`.
from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.git_repo(s.dir / "repo")
    repos.write(repo / "a.txt", "hello\n")
    repos.git(repo, "add", "a.txt")
    tui = s.start(cwd=repo)  # bare: the harness adds only --no-update-check
    tui.wait_for("Pull requests")
    tui.reject("Unstaged changes")
    tui.keys("q").wait_exit()

    tui = s.start("tui", cwd=repo)
    tui.wait_for("Unstaged changes")
    tui.reject("Pull requests")
    tui.keys(":q!", "Enter").wait_exit()

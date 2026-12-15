#!/usr/bin/env python3
# Covers fork feedback: opening a multi-commit review leaves commits hidden until explicitly toggled.
from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.git_repo(s.dir / "repo")
    tui = s.start("tui", cwd=repo)
    tui.wait_for("Unstaged changes")
    tui.keys("j", "j", "Space", "Space", "Enter")
    tui.wait_for("Files · 0/8").settle()
    tui.reject(r"┌ Commits")
    tui.keys(";s").wait_for(r"┌ Commits")
    tui.quit()

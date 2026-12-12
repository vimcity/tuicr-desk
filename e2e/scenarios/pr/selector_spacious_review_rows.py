#!/usr/bin/env python3
# Covers the local Prdesk styling pass: separate PR metadata/title rows, selection fill and row-aware scrolling.
import re

from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.pr_repo(s.dir / "repo")
    tui = s.start("tui", "--theme", "catppuccin-frappe", cwd=repo, cols=120, rows=18, env={"E2E_LIST_ROWS": "12"})
    tui.wait_for("Pull Requests").keys("Tab").wait_for("Row 1 alpha").settle()
    rows = tui.screen(join=False).splitlines()
    title_row = next(i for i, row in enumerate(rows) if "Row 1 alpha" in row)
    assert "#1 " not in rows[title_row], "PR title must have its own row, separate from metadata"
    assert "#1 " in rows[title_row - 1] and "alice" in rows[title_row - 1], rows
    assert "feature/greet" in rows[title_row - 1], "PR metadata must show the source branch"
    assert not rows[title_row + 1].strip("│ "), "PR entries need a blank separator row"

    tui.keys(*(["j"] * 11)).wait_for("Row 12 beta").settle()
    tui.resize(80, 12).wait_for("Row 12 beta").settle()
    tui.keys("k").wait_for("Row 11 alpha")
    tui.keys("/", "Row 1 alpha", "Enter").wait_for(r"\b1 loaded").settle()
    tui.expect("Row 1 alpha").reject(re.escape("Row 12 beta"))
    tui.keys("Enter").wait_for("PR Description")
    tui.quit()

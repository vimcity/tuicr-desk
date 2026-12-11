#!/usr/bin/env python3
# Covers requested visual hierarchy: breathing room, self-explanatory statuses and nonduplicated context.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--refresh-seconds", "0", cols=160, rows=42)
    tui.wait_for("3 shown")
    assert "Prdesk" in tui.screen().splitlines()[0], "padding belongs around text, not in empty chrome rows"
    assert "3 shown / 3 loaded" not in tui.screen(), "equal loaded/shown counts repeat the same information"
    for value in ("review !", "checks ✓", "2 reviewers", "1 thread"):
        tui.check(value, f"row status needs a readable label, not an ambiguous glyph: {value}")
    assert tui.screen().count("Preserve draft comments") == 1, "preview unnecessarily repeats the visible row title"
    print("DASHBOARD HIERARCHY\n" + tui.screen(colors=True))
    tui.keys("q").wait_exit()
    review = s.pr_open()
    review.wait_for("More description text here")
    header = review.screen().splitlines()[0]
    assert "Add greeting and tweak README" not in header, "top bar repeats the PR title shown in the description"
    assert "gh:octo/demo/pr/1" not in header, "top bar exposes a redundant internal session identifier"
    review.check("PR Mode · octo/demo#1", "compact top bar lost PR identity")
    print("REVIEWER HIERARCHY\n" + review.screen(colors=True))
    review.quit()

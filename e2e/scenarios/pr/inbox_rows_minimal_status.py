#!/usr/bin/env python3
# Compact rows carry bare status glyphs (review, checks) plus an open-thread
# marker; the words review/checks/reviewers/threads live in preview and details.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--theme", "catppuccin-frappe", "--refresh-seconds", "0", cols=160, rows=42)
    tui.wait_for("3 shown")
    tui.check("Reviewers", "preview must still name requested reviewers")
    tui.keys("p")
    tui.wait_gone("Reviewers")
    tui.check(r"[✓!×—] [✓!×—]", "rows need bare review/checks status glyphs")
    tui.check(r"1●", "rows need an open-thread marker")
    tui.check("fix/drafts", "branch missing from the compact row")
    tui.reject(r"review [✓!×—]", window=0.5)
    tui.reject(r"\d+ reviewers?", window=0.5)
    tui.reject(r"\d+ threads?", window=0.5)
    tui.keys("p").wait_for("Reviewers")
    tui.check("1 open", "preview keeps the thread count")
    tui.keys("d").wait_for("Threads")
    tui.check("@bob", "details keep requested reviewers")
    tui.keys("q").wait_for("Pull requests").keys("q").wait_exit()

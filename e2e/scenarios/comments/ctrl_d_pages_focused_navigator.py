#!/usr/bin/env python3
# Regression: Ctrl-D / Ctrl-U must page the panel that has focus, not always the
# diff. With the comment navigator focused, Ctrl-D advances the navigator's own
# selection (its title position moves) instead of scrolling the diff underneath.
# The file-list and commit-selector panes got the same treatment; the navigator
# is the one whose selection is readable as text, so it carries the e2e.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.diff()
    # One file comment in each of the first three files: the navigator lists three rows.
    tui.comment("first note", key="C")
    tui.keys("}").settle().comment("second note", key="C")
    tui.keys("}").settle().comment("third note", key="C")
    tui.wait_for(r"Comments · [123]/3")

    # Focus the navigator (Tab: diff -> commit selector -> comments) and walk to the top.
    tui.keys("Tab").settle().keys("Tab").settle()
    tui.keys("k", "k", "k").wait_for(r"Comments · 1/3")

    # Ctrl-D pages the navigator itself: the selection leaves the first row.
    # Before the fix this fell through to the diff, so the title never moved.
    tui.keys("C-d").wait_for(r"Comments · [23]/3")
    tui.quit()

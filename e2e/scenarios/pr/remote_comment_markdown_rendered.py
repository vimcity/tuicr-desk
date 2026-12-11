#!/usr/bin/env python3
# Remote read-only comment bodies (issue comments and review summaries) render
# as Markdown: no raw ** markers, no <details>/<summary>/HTML-comment noise.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.pr_open(variant="remote_comment_markdown")
    tui.wait_for("Configuration")
    # Review summaries load asynchronously; wait for the summary box itself.
    tui.wait_for(r"\[github @svcacct-sie-fusion")
    screen = tui.screen()
    for raw in (
        "**Bold**",
        "**worktree ignores**",
        "<details>",
        "<summary>",
        "</details>",
        "<!--",
        "<sub>",
    ):
        assert raw not in screen, f"remote comment still exposes raw Markdown/HTML: {raw}"
    for visible in (
        "CodeFusion Code Review",
        "Issue comment",
        "Bold",
        "worktree ignores",
        "metrics row",
    ):
        tui.check(visible, f"rendering lost comment content: {visible}")
    print("RENDERED REMOTE COMMENTS\n" + tui.screen(colors=True))
    tui.quit()

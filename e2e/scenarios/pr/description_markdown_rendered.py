#!/usr/bin/env python3
# Covers GitHub-like read-only descriptions: rendered headings, quotes, lists, inline code and padded code blocks.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    tui = s.pr_open(variant="markdown_preview")
    tui.wait_for("Quoted")
    screen = tui.screen()
    for raw in ("# Summary", "> Quoted", "**important**", "`code`", "```rust", "[Documentation]("):
        assert raw not in screen, f"description still exposes raw Markdown syntax: {raw}"
    for visible in ("Summary", "important", "First item", "Second", "fn main", "Documentation", "Tested"):
        tui.check(visible, f"rendering lost description content: {visible}")
    tui.check("│ Quoted", "quote needs a styled quote rail")
    tui.check("╭─ rust", "code needs a padded language-labelled block")
    print("RENDERED MARKDOWN\n" + tui.screen(colors=True))
    tui.resize(90, 42).wait_for("Quoted")
    tui.keys("r").wait_for("═══ ✓ PR #1").wait_gone("Quoted")
    tui.keys("r").wait_for("Quoted")
    tui.quit()

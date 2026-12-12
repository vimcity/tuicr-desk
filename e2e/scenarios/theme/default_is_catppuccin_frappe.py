#!/usr/bin/env python3
# The fork defaults to catppuccin-frappe everywhere, not just the inbox dashboard. With no theme
# configured, the local target selector must render frappé accents (the active "Local" tab chip
# paints theme.bg_highlight = frappé surface1) instead of falling back to the built-in dark palette.
import re

from e2e import Scenario, repos, scenario


def background_at(screen: str, token: str) -> tuple[int, ...]:
    colors = re.findall(r"\x1b\[48;2;(\d+);(\d+);(\d+)m", screen[: screen.index(token)])
    return tuple(int(value) for value in colors[-1])


@scenario
def main(s: Scenario) -> None:
    repo = repos.git_repo(s.dir / "repo")
    tui = s.start("tui", cwd=repo)
    tui.wait_for("Local")
    colored = tui.screen(colors=True)
    # Active "Local" tab chip background is theme.bg_highlight: frappé surface1 (81,87,109).
    # The built-in dark default would be (70,70,70).
    got = background_at(colored, "Local")
    assert got == (81, 87, 109), (
        f"selector must default to catppuccin-frappe like the inbox; "
        f"active-tab background is {got}, expected frappé surface1 (81, 87, 109)"
    )
    tui.quit()

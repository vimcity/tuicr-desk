#!/usr/bin/env python3
# Covers legacy identity styling: compact borders, short repo titles, account-aware colors and intact identity.
import re

from e2e import Scenario, scenario


def foreground_at(screen: str, token: str) -> tuple[int, ...]:
    colors = re.findall(r"\x1b\[38;2;(\d+);(\d+);(\d+)m", screen[: screen.index(token)])
    return tuple(int(value) for value in colors[-1])


def background_at(screen: str, token: str) -> tuple[int, ...]:
    colors = re.findall(r"\x1b\[48;2;(\d+);(\d+);(\d+)m", screen[: screen.index(token)])
    return tuple(int(value) for value in colors[-1])


@scenario
def main(s: Scenario) -> None:
    tui = s.start("inbox", "--theme", "catppuccin-frappe", "--refresh-seconds", "0", cols=160, rows=42)
    tui.wait_for("3 shown")
    assert "┐  ┌" not in tui.screen(), "remove padding between pane borders; keep padding around text instead"
    tui.check("platform/api#1", "full repository identity must remain in the preview")
    tui.keys("p").wait_gone("CHANGES")
    tui.check("api#1", "row should show the short repository name")
    assert "platform/api#1" not in tui.screen(), "row wastes space repeating the organization"
    calls = tui.forge_calls(
        where=lambda c: isinstance(c.get("body"), dict) and "PrdeskInbox" in c["body"].get("query", "")
    )
    assert calls and "viewer { login }" in calls[0]["body"]["query"], (
        "own/other colors must use the authenticated host account"
    )
    colored = tui.screen(colors=True)
    assert foreground_at(colored, "api#1") == (140, 170, 238), "your PR should retain the original blue signal"
    assert foreground_at(colored, "worker#2") == (244, 184, 228), "other authors' PRs should retain the pink signal"
    assert foreground_at(colored, "@alice") != foreground_at(colored, "@sam"), "different names need distinct colors"
    tui.keys("p").wait_for("Reviewers")
    colored = tui.screen(colors=True)
    assert background_at(colored, "review required") == (229, 200, 144), (
        "pending status badge needs the readable yellow signal"
    )
    print("IDENTITY COLORS\n" + colored)
    tui.keys("/", "platform/api", "Enter").wait_for("1 shown")
    tui.check("api#1", "full owner/repo filtering must still work")
    tui.keys("Enter").wait_for("PR Mode · platform/api#1")
    tui.cmd("q").wait_for("1 shown").keys("q").wait_exit()

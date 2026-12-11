#!/usr/bin/env python3
# Covers Prdesk replacement: A -> B -> A retains revision-scoped drafts and the dashboard selection/filter.
from e2e import Scenario, pr_comment, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repos.write(s.dir / "config" / "tuicr" / "config.toml", 'copy_on_quit = "never"\n')
    tui = s.start("inbox", "--refresh-seconds", "0", keep=True)
    tui.wait_for("3 shown").keys("/", "alice", "Enter").wait_for("2 shown")
    tui.keys("j", "Enter").wait_for("PR Mode").wait_for("Add greeting")
    pr_comment(tui, "keep this draft across dashboard switches")
    tui.cmd("wq").wait_for("Prdesk").wait_for("2 shown")
    tui.check("/alice", "review return lost the dashboard filter")
    tui.keys("k", "Enter").wait_for("PR Mode")
    tui.cmd("summary").wait_for("SUMMARY").reject("keep this draft")
    tui.keys("Escape").wait_gone("SUMMARY")
    tui.cmd("q").wait_for("Prdesk").wait_for("2 shown")
    tui.keys("j", "Enter").wait_for("PR Mode")
    tui.cmd("summary").wait_for("SUMMARY").wait_for("keep this draft across dashboard switches")
    tui.keys("Escape").wait_gone("SUMMARY")
    tui.cmd("q").wait_for("Prdesk")
    assert tui.posts() == [], "switching reviews posted a draft"
    tui.keys("q").wait_exit()

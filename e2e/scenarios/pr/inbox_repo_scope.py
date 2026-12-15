#!/usr/bin/env python3
# Inbox repo scope: started inside a GitHub checkout, a 5th tab lists every open
# PR of that project -- not just the ones assigned to or created by the viewer.
# Outside a checkout (or on another host) the tab does not exist.
from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.pr_repo(s.dir / "repo")
    tui = s.start("inbox", "--refresh-seconds", "0", cwd=repo)
    tui.wait_for("3 shown")
    tui.check(r"5 octo/demo", "no repo scope tab for the checkout's project")
    mark = tui.forge_mark()
    tui.keys("5").wait_for("repo:octo/demo")
    calls = tui.forge_calls(
        where=lambda c: isinstance(c.get("body"), dict) and "PrdeskInbox" in c["body"].get("query", ""),
        since=mark,
    )
    queries = [v for c in calls for k, v in c["body"]["variables"].items() if k.startswith("q")]
    assert queries and all("repo:octo/demo" in q and "@me" not in q for q in queries), (
        f"repo scope must query every open PR of the project: {queries}"
    )
    tui.quit()
    outside = s.start("inbox", "--refresh-seconds", "0", name="outside", cwd=s.dir)
    outside.wait_for("3 shown")
    outside.reject(r"5 octo")
    outside.quit()

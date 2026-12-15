#!/usr/bin/env python3
# Covers fork feedback: bare launch scopes all personal tabs to the current checkout; inbox stays global.
from e2e.waits import wait_cmd

from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.pr_repo(s.dir / "repo")
    tui = s.start(cwd=repo)
    tui.wait_for("shown").settle()
    tui.check("1 shown", "repo-scoped dashboard displayed another repository")
    queries = [
        v
        for c in tui.forge_calls()
        if isinstance(c.get("body"), dict)
        for k, v in c["body"].get("variables", {}).items()
        if k.startswith("q")
    ]
    assert queries and all("repo:octo/demo" in q for q in queries), f"bare launch leaked cross-repo queries: {queries}"
    for key in ("2", "3", "4"):
        mark = tui.forge_mark()
        tui.keys(key)
        wait_cmd(10, lambda mark=mark: bool(tui.forge_calls(since=mark)))
        queries = [
            v
            for c in tui.forge_calls(since=mark)
            if isinstance(c.get("body"), dict)
            for k, v in c["body"].get("variables", {}).items()
            if k.startswith("q")
        ]
        assert queries and all("repo:octo/demo" in q for q in queries), f"personal tab escaped checkout: {queries}"
    tui.keys("q").wait_exit()
    global_tui = s.start("inbox", "--refresh-seconds", "0", cwd=repo, name="global")
    global_tui.wait_for("3 shown")
    queries = [
        v
        for c in global_tui.forge_calls()
        if isinstance(c.get("body"), dict)
        for k, v in c["body"].get("variables", {}).items()
        if k.startswith("q")
    ]
    assert queries and all("repo:" not in q for q in queries), "explicit inbox must stay global"
    global_tui.keys("q").wait_exit()

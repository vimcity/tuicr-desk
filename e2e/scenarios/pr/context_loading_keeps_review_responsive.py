#!/usr/bin/env python3
# Regression: optional whole-file line counts loaded synchronously on the UI
# thread, freezing PR open. The review must render and stay responsive while
# the counts load in the background.
from e2e.waits import wait_grep

from e2e import Failure, Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    hold = s.dir / "hold"
    hold.mkdir(parents=True)
    (hold / "gate").touch()
    repo = repos.pr_repo(s.dir / "repo")
    tui = s.start(
        "pr",
        "1",
        cwd=repo,
        env={"E2E_VARIANT": "threads_and_commits", "E2E_HOLD_DIR": str(hold), "E2E_HOLD_CONTEXT": "1"},
    )
    wait_grep(tui.forge_log, "HELD blob_texts")
    try:
        tui.wait_for("PR Description", 2)
        tui.cmd("diff").wait_for("side-by-side", 2)
    except Failure as error:
        raise AssertionError("review must render and accept keys while optional context is stalled") from error
    (hold / "release").touch()
    wait_grep(tui.forge_log, "RELEASED blob_texts")
    tui.quit()

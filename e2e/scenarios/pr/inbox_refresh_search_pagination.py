#!/usr/bin/env python3
# Covers Prdesk replacement: scope caching, pagination, native search, failure retention and narrow details.
from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    assert "inbox" in s.cli("--help"), "missing the cross-repository inbox entry point"
    fail = s.dir / "fail-inbox"
    tui = s.start(
        "inbox",
        "--org",
        "acme",
        "--refresh-seconds",
        "0",
        env={"E2E_INBOX_PAGES": "1", "E2E_INBOX_FAIL_FILE": str(fail)},
    )
    tui.wait_for("3 shown").wait_for("next page")
    tui.keys("n").wait_for("6 shown").wait_for("Next page")
    tui.keys("2").wait_for("1 shown").wait_for("octo/demo#1")
    tui.keys("3").wait_for("1 shown").wait_for("Preserve draft comments")
    tui.keys("1").wait_for("6 shown")
    before = len(tui.forge_calls())
    tui.keys("/", "alice", "Enter").wait_for("4 shown")
    fail.touch()
    tui.keys("R").wait_for("simulated inbox request failure")
    tui.check("4 shown", "failed refresh discarded cached rows")
    tui.check("/alice", "failed refresh discarded the filter")
    assert len(tui.forge_calls()) > before
    fail.unlink()
    tui.keys("R").wait_gone("simulated inbox request failure").wait_for("2 shown")
    tui.keys("Escape").wait_for("3 shown").keys("S").wait_for("GitHub search:")
    tui.type("repo:octo/demo label:bug is:open").keys("Enter").wait_for("Search").wait_for("3 shown")
    calls = tui.forge_calls(
        where=lambda c: isinstance(c.get("body"), dict) and "PrdeskInbox" in c["body"].get("query", "")
    )
    queries = [v for c in calls for k, v in c["body"]["variables"].items() if k.startswith("q")]
    assert any("repo:octo/demo label:bug" in q for q in queries)
    assert all("org:acme" in q for q in queries), "organization constraint was lost"
    tui.resize(80, 24).wait_for(r"\+142").keys("d").wait_for("Created")
    tui.check("fix/drafts", "narrow details lost the branch")
    tui.keys("Escape").wait_for("Pull requests").keys("q").wait_exit()

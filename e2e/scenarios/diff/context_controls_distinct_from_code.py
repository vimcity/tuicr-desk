#!/usr/bin/env python3
# Covers the local Prdesk styling pass: expansion actions are accented UI controls in both diff layouts.
from e2e import Scenario, repos, scenario


@scenario
def main(s: Scenario) -> None:
    repo = repos.empty_repo(s.dir / "repo")
    repos.write(repo / "context.rs", "".join(f"// context {i}\n" for i in range(1, 101)))
    repos.git(repo, "add", "context.rs")
    repos.git(repo, "commit", "-qm", "base")
    text = (repo / "context.rs").read_text().replace("// context 5\n", "// changed context 5\n")
    repos.write(repo / "context.rs", text.replace("// context 70\n", "// changed context 70\n"))
    tui = s.start("--theme", "catppuccin-frappe", "-w", cwd=repo)
    tui.wait_for("changed context 5").wait_for(r"expand \(20 lines\)").settle()
    for layout in ("unified", "side-by-side"):
        tui.expect(r"expand \(20 lines\).*\[Enter\]")
        controls = [row for row in tui.screen(colors=True, join=False).splitlines() if "expand (20 lines)" in row]
        assert controls and all("38;2;140;170;238" in row for row in controls), (
            f"{layout}: expansion controls must use the theme accent, not the dim code-comment color"
        )
        if layout == "unified":
            tui.cmd("diff").wait_for("Diff view mode: side-by-side").settle()
    tui.cursor_on(r"expand \(20 lines\)").keys("Enter").wait_for("context 28")
    tui.quit()

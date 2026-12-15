# tuicr

A personal fork of [agavra/tuicr](https://github.com/agavra/tuicr), with a
GitHub/GitHub Enterprise dashboard around its existing review engine. This is not a separate diff renderer or review implementation.

## What's different

- An inbox combining authored, review-requested and commented-on PRs; bare
  launch scopes these tabs to your current repository.
- Rendered Markdown tables and a commit pane hidden by default (`;s` reveals it).
- Readable rows with creators, head/base branches, colored `+/-` counts, labels,
  review/check status and themed details.
- Search, filtering, sorting, pagination and background refresh.
- Open a review and return to the same queue; tuicr retains revision-scoped drafts
  and review progress.
- Thread replies/resolution and confirmed merge, close/reopen and branch updates.
- Catppuccin Frappé defaults, shared semantic formatting and clearer diff controls.

## Build and run

Requires a stable Rust toolchain and an authenticated [GitHub CLI](https://cli.github.com/).

```sh
git clone https://github.com/vimcity/tuicr-desk.git
cd tuicr-desk
cargo build --release --locked
tuicr inbox

# Enterprise / organization / native search:
tuicr inbox --host github.company.com --org my-team
tuicr inbox --query 'repo:my-team/service label:bug is:open'
```

The one binary is `tuicr` (`target/release/tuicr`); bare `tuicr` opens the
dashboard filtered to your current GitHub repository. `tuicr inbox` opens the
global queue instead. Outside a matching checkout, both are global. Local review stays explicit:
`tuicr tui`, or review flags like `-w`, `-r` and `--stdin` on the bare command.
No checkout is needed to review a PR. With [Task](https://taskfile.dev/), use
`task build`, `task run` and `task check`.

Install the binary for use from any directory:

```sh
task install                        # ~/.local/bin/tuicr
# Custom destination: task install INSTALL_DIR="$HOME/bin"
tuicr inbox                         # dashboard
tuicr pr https://github.com/OWNER/REPO/pull/123
```

Ensure the install directory is on `PATH`. Installation copies files; the
installed commands do not depend on keeping this checkout. To update, pull this
fork and rerun `task install`; do not use upstream's `tuicr update`.

**Keys:** `1`–`4` switch scopes, `/` filters, `S` searches, `d` expands details,
`p` toggles the side preview, `Enter` opens a review, and `:q` / `:wq` returns
to the dashboard. `?` shows help.

## Scope and safety

The dashboard is GitHub/GHE-only; upstream's other review backends remain.
Writes require explicit confirmation. Legacy preferences/drafts are not imported,
and this is not a notification daemon or a replacement for team-specific merge
policy. See [workflow, safeguards and limits](docs/DASHBOARD.md).

Build this fork from source: upstream Homebrew/crates.io installs do not contain
these changes. Update with Git and rebuild, not `tuicr update`. No fork binaries
or packages are released yet; upstream release automation is disabled in forks.

## Development

```sh
task check  # formatting, Clippy and Rust tests
TUICR_BIN=target/release/tuicr uv run --python 3.14 e2e/run.py
```

[Configuration](docs/CONFIG.md) · [Keys](docs/KEYBINDINGS.md) ·
[CLI](docs/CLI.md) · [E2E tests](e2e/README.md)

## Upstream and license

All credit for the underlying reviewer goes to tuicr's contributors. Upstream
history and the [MIT license](LICENSE) are preserved. `main` contains this fork's
additions alongside upstream updates.

To pull in future upstream changes without rewriting your published history:

```sh
# Once, in a fresh clone:
git remote add upstream https://github.com/agavra/tuicr.git
# For each update (start with a clean worktree):
git switch main
git fetch upstream
git merge upstream/main
# Resolve conflicts, then verify before pushing:
task check
task build
TUICR_BIN=target/release/tuicr uv run --python 3.14 e2e/run.py
git push origin main
```

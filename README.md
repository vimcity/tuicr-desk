# tuicr-desk

A personal fork of [agavra/tuicr](https://github.com/agavra/tuicr), adding **Prdesk**:
a cross-repository GitHub/GitHub Enterprise dashboard around tuicr's existing
review engine. This is not a separate diff renderer or review implementation.

## What's different

- An inbox combining authored, review-requested and commented-on PRs.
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
git clone --branch prdesk https://github.com/vimcity/tuicr-desk.git
cd tuicr-desk
cargo build --release --locked
./scripts/prdesk

# Enterprise / organization / native search:
./scripts/prdesk --host github.company.com --org my-team
./scripts/prdesk --query 'repo:my-team/service label:bug is:open'
```

The binary is `target/release/tuicr`; `scripts/prdesk` launches `tuicr inbox`.
No checkout is needed to review a PR. With [Task](https://taskfile.dev/), use
`task build`, `task run` and `task check`.

**Keys:** `1`–`4` switch scopes, `/` filters, `S` searches, `d` expands details,
`Enter` opens a review, and `:q` / `:wq` returns to the dashboard. `?` shows help.

## Scope and safety

The dashboard is GitHub/GHE-only; upstream's other review backends remain.
Writes require explicit confirmation. Legacy preferences/drafts are not imported,
and this is not a notification daemon or a replacement for team-specific merge
policy. See [workflow, safeguards and limits](docs/PRDESK.md).

Build this fork from source: upstream Homebrew/crates.io installs do not contain
these changes. Update with Git and rebuild, not `tuicr update`. No fork binaries
or packages are released yet; upstream release automation is disabled in forks.

## Development

```sh
task check  # formatting, Clippy and Rust tests
TUICR_BIN=target/release/tuicr uv run --python 3.12 e2e/run.py
```

[Configuration](docs/CONFIG.md) · [Keys](docs/KEYBINDINGS.md) ·
[CLI](docs/CLI.md) · [E2E tests](e2e/README.md)

## Upstream and license

All credit for the underlying reviewer goes to tuicr's contributors. Upstream
history and the [MIT license](LICENSE) are preserved. The `prdesk` branch carries
this fork's additions; `main` remains the upstream snapshot supplied by GitHub.

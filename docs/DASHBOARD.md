# Dashboard and reviewer

The dashboard is part of tuicr in
[vimcity/tuicr-desk](https://github.com/vimcity/tuicr-desk), a fork of
[agavra/tuicr](https://github.com/agavra/tuicr). It reuses tuicr's complete
reviewer rather than maintaining another diff/review engine.

## Run it

```sh
cd tuicr-desk
cargo build --release --locked
tuicr inbox          # global queue; bare `tuicr` scopes to the current repo
# Enterprise / organization / native GitHub search:
tuicr inbox --host github.company.com --org my-team
tuicr inbox --query 'repo:my-team/service label:bug is:open'
```

Bare `tuicr` (no subcommand, no review flags) opens the dashboard, restricting all
personal tabs and searches to the current GitHub checkout when its host matches.
Explicit `tuicr inbox` stays global, including when launched inside a checkout; the local
review TUI stays explicit via `tuicr tui` or review flags (`-w`, `-r`,
`--stdin`, `--file`, …).

With Task installed, use `task build`, `task run -- --host HOST --org ORG` and
`task check` from this repository. `run` builds before launching; the executable
is `target/release/tuicr`. These commands do not install anything globally.

Run the dashboard from any directory; no checkout is required. Authentication stays with `gh`.
Host precedence is `--host`, `GH_HOST`, then `github.com`. Dashboard rows always
open a canonical URL on that host; no checkout or branch is changed.

The whole app — target selector, diff views, and dashboard — defaults to Catppuccin
Frappé unless theme/appearance config or CLI options choose otherwise, so every panel
shares one palette instead of the selector falling back to a different theme. The
dashboard paints an opaque background; the local diff views keep their transparent
panel background. All bundled/custom themes still work. Theme and appearance CLI
choices are forwarded to the reviewer. For persistent review
preferences, merge [examples/dashboard-config.toml](../examples/dashboard-config.toml)
into your existing tuicr config, rather than overwriting it.

## Everyday flow

1. Leave tuicr open as the attention queue. The inbox combines authored,
   review-requested (including team requests), and commented-on open PRs.
2. Use `1`–`4` / `Tab` for Inbox, Requested, Authored, Commented. `/` filters loaded
   metadata; `S` runs a GitHub-native search across repositories. `Esc` clears a
   filter. `s` cycles update age, diff size, creation age and repository sorting.
   Started inside a checkout, `5` adds a Repo tab: every open PR of that
   project (`is:open repo:<owner>/<name>`), not just the ones you authored or
   were asked to review.
3. Rows show repository/number, creator, green additions/red deletions, update
   age and title. A colored branch pair sits beside two bare status glyphs —
   review and checks, each `✓/!/×/—` — plus an `●N` marker when threads are
   open; the labelled words (`review required`, reviewer and thread counts)
   live in the preview and details, keeping rows scannable.
   Outcomes use green, yellow, red and muted Catppuccin theme roles; `+` marks
   incomplete counts. Only the branch uses a Nerd Font pictogram: important
   statuses no longer require guessing what an icon means.
   Repository labels omit the owner unless names collide; the preview retains
   full owner/repo identity, and filtering/opening still use that full identity.
   As in the original Go app, blue means **your PR**, pink means **another
   author's PR**—not repository ownership. The authenticated login comes from
   the same host's GraphQL response; unknown identity is neutral. Usernames
   have stable, case-normalized theme-relative colors across authors, reviewers
   and comment headers. PR titles are bold; identity metadata is regular weight.
   Pane borders sit together, with padding inside the content rather than a
   blank gutter or empty header rows.
   Labels and full status text live in the preview. `p` hides/shows it and `d`
   expands details on any terminal. The side preview omits identity already
   visible in the selected row; expanded details retain it, and long titles are
   kept in the preview when the row cannot show them fully. `j/k` and
   `PageUp/PageDown` scroll expanded details; `Ctrl-D`/`Ctrl-U` scroll half a
   page (details when open, else the queue). Created/updated/commit ages and full
   branch names remain available there when row space is tight.
   Details share the same themed formatting in the sidebar and expanded view:
   Changes, Status, Activity, Labels, Description and Revision sections; aligned
   fields, label chips, requested users/teams, colored diff counts and semantic
   status badges. Reviewer requests cover the first 30, with `+ more` when
   truncated. Descriptions reuse the reviewer's Markdown highlighting. Success,
   pending and failure badges also use `✓`, `!` and `×`, not color alone.
4. `Enter` opens the selected PR in the existing continuous tuicr review TUI.
   The dashboard keeps its loading screen visible during PR fetching rather
   than exposing the shell. The reviewer uses one PR heading, themed status,
   branch/reviewer/check rows, and Markdown headings/emphasis/link styles.
   Read-only descriptions render headings, emphasis, quotes, ordered/bulleted
   lists, task lists, inline code, fenced code blocks and links without source
   markers. Quotes have rails; code blocks have padding, a language label and
   syntax colors. Link destinations remain visible, and images display their
   alt text and URL without fetching them. Raw source stays in comment editors.
   GFM tables render aligned, styled cells with wrapping at the available width; interactive HTML and image rendering are not implemented.
   Optional full-file line counts load in the background, so a slow context
   request cannot freeze scrolling or commit selection.
   Its split/unified diffs, context controls, line/range/file/summary comments,
   pending reviews, approve/request-changes and revision-scoped draft/progress
   persistence remain the review engine. Remote read-only comment bodies —
   top-level issue comments and review summaries — render as Markdown too:
   emphasis, headings, lists and links are styled, and raw HTML noise
   (`<details>`, `<summary>`, comments, `<sub>`) is collapsed rather than shown
   verbatim. `?` shows its keys; `:submit` starts its existing confirmed
   review flow.
5. `:q` returns to the same dashboard/filter/selection. Use `:wq` to save review
   marks before returning; the existing copy/unsaved-change prompts still apply.
   Opening A → B → A reloads each PR's own persisted drafts, not another PR's.
   `:prs` inside the reviewer is still tuicr's repository picker, **not** this
   global dashboard. Quit the reviewer to return to the global queue.
6. `t` reads the selected PR's threads without leaving the dashboard. `j/k`
   select, `PageUp/PageDown` scroll; `r` composes a reply (paste supports multiline,
   `Alt-Enter` inserts a newline), `x` resolves/reopens, `R` reloads, `Esc` returns.
   Reply text is previewed and requires `y` to send. Cancelled replies are not
   persisted as drafts. `B` opens the PR in a browser, including from threads.
7. `m` opens merge confirmation; choose `1` squash, `2` merge commit, or `3`
   rebase when enabled by that repository. `x` confirms close/reopen; `u`
   confirms updating the head branch from base. Only explicit `y` sends writes.

The review target selector also supports upstream keymap configuration. For
example, `[keys.targets]` with `"f" = "refresh-pr-list"` rebinds its queue refresh;
`:prs!` is the registered `open-prs-refresh` action. This is separate from the
global dashboard's own keys.

## Refresh and safety

- Requests run off the UI thread. Each scope keeps its own in-memory rows,
  filter, selected PR and sort. Old rows remain visible during refresh/failure.
- `R` refreshes the first result window, retaining the selected identity if it is
  still in that window. `n` loads the next page. Background refresh defaults to
  120 seconds; `--refresh-seconds 0` disables it.
- Global inbox rows persist to a per-host disk cache
  (`<cache dir>/tuicr/inbox/<host>.json`). The next start renders them
  immediately and the first successful refresh replaces them; repo-scoped launches do not read or overwrite this global cache; a failed refresh
  keeps them on screen. The cache is display-only — opening a PR always
  fetches a fresh snapshot.
- New native searches cannot be overwritten by late results for an old query.
  Duplicate PRs from overlapping sources collapse by repository and number.
- Before a PR action, the current head/state must still match the confirmed row.
  Merge and branch update also carry server-side expected-head guards. Closing
  has a fresh preflight check but GitHub provides no atomic head guard for it.
  GitHub enforces permissions and branch protection; there is no admin/force or
  auto-merge fallback. Team-specific/Prow workflows remain external.
- Thread writes recheck the thread's PR identity and resolution permissions/state.
  No write is retried automatically. On an uncertain result, inspect/refresh
  before manually trying again. The dashboard waits for an in-flight write
  before allowing normal quit.
- Search metadata never substitutes for the reviewer's fresh revision validation.
  PR drafts retain upstream's host/repo/number/head identity and storage. Data from other review tools is neither imported nor deleted.

## Explicit limits

- The dashboard is GitHub/GHE-only; the original reviewer still supports its
  other forges. GitHub search caps each source at 1,000 results; the UI warns
  when broader queries need narrowing. Filtering and sorting cover loaded rows.
- Rows include up to 20 labels and indicate more. Open-thread counts cover the
  first 100 threads and use a `+` suffix for an incomplete count. The threads
  view paginates threads; a discussion exceeding 100 comments is refused with
  browser guidance, rather than silently presenting a complete conversation.
- This is an on-demand terminal queue, not a background notification service.
  No recently-merged default bucket, custom legacy title rules, Prow commands,
  automatic checkout, or legacy preference/draft importer is added.
- Real enterprise permissions and team merge policy still require human
  acceptance. No live reviews, replies, merges or lifecycle actions were sent
  during development; tests use fake forges.

## Verification

The new entry point/metadata scenario and scope/pagination/action/thread scenarios
were observed red against the pre-dashboard binary (`missing the cross-repository
inbox entry point`), then green against the implementation. A further integration
scenario verifies that switching PRs retains drafts without posting them. Unit
tests cover identity deduplication, refresh retention, stale responses, GraphQL
errors, pagination, head guards, thread permissions, stdin payloads, terminal
control sanitization, adaptive layouts and diff-stat colors.

Earlier styling/queue scenarios remain: spacious selected rows, row-aware resize,
accented `[Enter]` expansion controls, and repository-selector continuity.

Pre-upstream-merge verification: **192 e2e scenarios: 184 pass, 0 fail, 8 skip**
(Mercurial/Jujutsu unavailable; installer source absent from the shallow checkout).
Cargo tests (3041 library tests plus binary/integration/doc tests), Clippy with
warnings denied, Rust formatting, pinned Ruff/ty, shell syntax and e2e harness
self-tests pass. Reviewer error propagation and browser completion were also
observed red before their fixes, then green.

Detail styling was observed red waiting for the missing `CHANGES` section, then
passed for both sidebar and expanded/scrollable views. Unit tests verify shared
palette roles in Frappé, Latte and Dark, readable unknown/failure states, empty
metadata, small layouts and terminal-control sanitization. The shared primitives
live in `src/ui/metadata.rs`; the list and details reuse its diff-stat formatting.

After consolidating the fork on `main` with 30 newer upstream commits, the full
suite reports **221 scenarios: 212 pass, 0 fail, 9 prerequisite skips**. Rust
checks pass with 3269 library tests plus binary/integration/doc tests. The
upstream configurable-keymap integration is covered by a red/green scenario:
disabling `R` and rebinding `refresh-pr-list` to `f` preserves the queue and makes
exactly one refresh request. The existing `:prs!` scenario also passes through
the new upstream action registry. Python 3.14 and the upstream-pinned lint/type
checks are used after this merge.

The commit pane defaults to hidden. Use `;s` / `:set commits!` to reveal it, or
set `show_commits = true` to show it on every new multi-commit review.

use std::cell::RefCell;
use std::collections::VecDeque;

use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};

use super::*;
use crate::forge::github::gh::{GhCommandResult, GhCommandRunner};
use crate::theme::{ThemeArg, resolve_theme};

fn fixture() -> Vec<Row> {
    serde_json::from_str(include_str!("../../e2e/data/github/inbox.json")).unwrap()
}
fn options() -> InboxOptions {
    InboxOptions {
        repo_scoped: false,
        host: "ghe.example.com".into(),
        org: None,
        query: None,
        refresh_seconds: 0,
    }
}
fn batch(rows: Vec<Row>) -> Batch {
    Batch {
        viewer: Some("alice".into()),
        rows,
        sources: vec![],
        limited: false,
    }
}
fn response(rows: &[Row]) -> String {
    let all: Vec<Value> =
        serde_json::from_str(include_str!("../../e2e/data/github/inbox.json")).unwrap();
    let nodes: Vec<_> = rows
        .iter()
        .map(|r| all.iter().find(|v| v["title"] == r.title).unwrap().clone())
        .collect();
    json!({"data": {"viewer":{"login":"alice"},"s0": {"nodes":nodes,"issueCount": nodes.len(),"pageInfo":{"hasNextPage":false,"endCursor":null}}}}).to_string()
}
#[derive(Default)]
struct Runner {
    responses: RefCell<VecDeque<String>>,
    calls: RefCell<Vec<(Vec<String>, Option<Value>)>>,
}
impl Runner {
    fn new(responses: Vec<String>) -> Self {
        Self {
            responses: RefCell::new(responses.into()),
            ..Self::default()
        }
    }
    fn record(&self, args: &[String], body: Option<&str>) -> GhCommandResult<String> {
        self.calls.borrow_mut().push((
            args.to_vec(),
            body.map(|s| serde_json::from_str(s).unwrap()),
        ));
        Ok(self
            .responses
            .borrow_mut()
            .pop_front()
            .expect("unexpected extra request"))
    }
}
impl GhCommandRunner for Runner {
    fn run(&self, args: &[String]) -> GhCommandResult<String> {
        self.record(args, None)
    }
    fn run_with_stdin(&self, args: &[String], body: &str) -> GhCommandResult<String> {
        self.record(args, Some(body))
    }
}
fn client(responses: Vec<String>) -> Client<Runner> {
    Client {
        host: "ghe.example.com".into(),
        runner: Runner::new(responses),
    }
}

#[test]
fn inbox_queries_union_personal_scopes_without_a_repository_or_unsafe_or_syntax() {
    let queries = Scope::Inbox.queries(Some("acme"), "", None);
    assert_eq!(queries.len(), 3);
    assert!(
        queries
            .iter()
            .all(|q| q.starts_with("is:pr is:open") && q.ends_with(" org:acme"))
    );
    assert!(queries[1].contains("review-requested:@me"));
    assert_eq!(
        Scope::Search.queries(None, "repo:team/service label:bug is:merged", None),
        vec!["is:pr repo:team/service label:bug is:merged"]
    );
}

#[test]
fn repo_scope_lists_every_open_pr_of_one_project_without_me_or_org() {
    let queries = Scope::Repo.queries(Some("acme"), "", Some("octo/demo"));
    assert_eq!(queries, vec!["is:pr is:open repo:octo/demo"]);
}

#[test]
fn repo_tab_only_exists_for_a_checkout_on_the_inbox_host() {
    // The test cwd is not a checkout on ghe.example.com, so no repo tab starts.
    let mut app = Dashboard::new(options());
    assert_eq!(app.tabs().len(), 4);
    app.repo = Some(ForgeRepository::github("ghe.example.com", "octo", "demo"));
    assert_eq!(app.tabs().last(), Some(&Scope::Repo));
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
    terminal
        .draw(|f| render::draw(f, &mut app, &theme))
        .unwrap();
    let header = {
        let buffer = terminal.backend().buffer();
        buffer.content[..buffer.area.width as usize]
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
    };
    assert!(header.contains("5 octo/demo"), "{header}");
}

#[test]
fn queue_deduplicates_by_repository_and_tracks_selection_not_row_number() {
    let mut queue = Queue::default();
    let mut rows = fixture();
    rows.extend(fixture());
    queue.apply(batch(rows), true);
    assert_eq!(queue.rows.len(), 3);
    queue.cursor = 1;
    let selected = queue.selected().unwrap().key();
    queue.filter = "alice".into();
    let mut rows = fixture();
    rows[0].updated_at = rows[2].updated_at;
    rows[1].updated_at = chrono::Utc::now();
    queue.apply(batch(rows), true);
    assert_eq!(queue.selected().unwrap().key(), selected);
    assert_eq!(queue.filter, "alice");
    queue.cycle_sort();
    assert_eq!(queue.selected().unwrap().key(), selected);
    queue.apply(batch(vec![]), true);
    assert!(queue.selected().is_none());
    assert_eq!(queue.cursor, 0);
}

#[test]
fn filtering_matches_all_requested_metadata_and_labels() {
    let row = fixture().remove(0);
    for query in [
        "platform/api",
        "#1 alice",
        "fix/drafts main",
        "team/platform bug",
        "preserve draft",
    ] {
        assert!(row.matches(query), "{query}");
    }
    assert!(!row.matches("nonexistent"));
    assert_eq!(row.open_threads(), "1 open");
    assert_eq!(row.checks(), "checks passed");
    let mut row = row;
    row.review_threads.page_info.has_next_page = true;
    assert_eq!(
        row.open_threads(),
        "1+ open",
        "a truncated connection must not claim an exact count"
    );
}

#[test]
fn graph_queries_use_explicit_host_and_typed_stdin_variables() {
    let rows = fixture();
    let client = client(vec![response(&rows)]);
    let page = client
        .load(&[Source::new("is:pr author:@me".into())])
        .unwrap();
    assert_eq!(page.rows.len(), 3);
    assert!(page.sources[0].done);
    let calls = client.runner.calls.borrow();
    assert!(
        calls[0]
            .0
            .windows(2)
            .any(|p| p == ["--hostname", "ghe.example.com"])
    );
    let body = calls[0].1.as_ref().unwrap();
    assert_eq!(body["variables"]["q0"], "is:pr author:@me");
    assert!(
        body["query"]
            .as_str()
            .unwrap()
            .contains("additions deletions changedFiles")
    );
}

#[test]
fn partial_graphql_errors_and_nonadvancing_pages_fail_closed() {
    let client = client(vec![
        json!({"data":{"s0":{"nodes":[]}},"errors":[{"message":"forbidden"}]}).to_string(),
    ]);
    assert!(
        client
            .load(&[Source::new("is:pr".into())])
            .unwrap_err()
            .to_string()
            .contains("forbidden")
    );
    let mut value: Value = serde_json::from_str(&response(&fixture())).unwrap();
    value["data"]["s0"]["pageInfo"] = json!({"hasNextPage":true,"endCursor":"same"});
    let client = self::client(vec![value.to_string()]);
    let source = Source {
        query: "is:pr".into(),
        cursor: Some("same".into()),
        done: false,
    };
    assert!(
        client
            .load(&[source])
            .unwrap_err()
            .to_string()
            .contains("did not advance")
    );
}

#[test]
fn malformed_identity_never_becomes_an_executable_review_target() {
    let mut value: Value = serde_json::from_str(&response(&fixture())).unwrap();
    value["data"]["s0"]["nodes"][0]["repository"]["nameWithOwner"] = json!("elsewhere/../../repo");
    let client = client(vec![value.to_string()]);
    assert!(
        client
            .load(&[Source::new("is:pr".into())])
            .unwrap_err()
            .to_string()
            .contains("identity")
    );
}

#[test]
fn merge_and_branch_updates_include_atomic_expected_head_guards() {
    for (action, method, field, expected) in [
        (Action::Merge, "squash", "sha", "2".repeat(40)),
        (Action::MergeCommit, "merge", "sha", "2".repeat(40)),
        (Action::Rebase, "rebase", "sha", "2".repeat(40)),
        (Action::Update, "", "expected_head_sha", "2".repeat(40)),
    ] {
        let row = fixture().remove(0);
        let client = client(vec![
            json!({"headRefOid":row.head_ref_oid,"state":"OPEN"}).to_string(),
            json!({"merged":true}).to_string(),
        ]);
        client.mutate(&row, action).unwrap();
        let calls = client.runner.calls.borrow();
        let body = calls[1].1.as_ref().unwrap();
        assert_eq!(body[field], expected);
        if !method.is_empty() {
            assert_eq!(body["merge_method"], method);
        }
        assert!(
            calls[0]
                .0
                .iter()
                .any(|s| s == "https://ghe.example.com/platform/api/pull/1")
        );
    }
}

#[test]
fn stale_revision_or_state_prevents_every_pr_mutation() {
    for fresh in [
        json!({"headRefOid":"4".repeat(40),"state":"OPEN"}),
        json!({"headRefOid":"2".repeat(40),"state":"CLOSED"}),
    ] {
        let client = client(vec![fresh.to_string()]);
        let row = fixture().remove(0);
        assert!(
            client
                .mutate(&row, Action::Close)
                .unwrap_err()
                .to_string()
                .contains("Nothing was sent")
        );
        assert_eq!(client.runner.calls.borrow().len(), 1);
    }
}

fn thread_node(repo: &str, allowed: bool) -> Value {
    json!({"data":{"node":{"id":"THREAD1","isResolved":false,"viewerCanResolve":allowed,"viewerCanUnresolve":true,"pullRequest":{"number":1,"repository":{"nameWithOwner":repo}}}}})
}
#[test]
fn thread_writes_recheck_identity_and_permissions_before_mutating() {
    let row = fixture().remove(0);
    for preflight in [
        thread_node("other/repo", true),
        thread_node("platform/api", false),
    ] {
        let client = client(vec![preflight.to_string()]);
        assert!(
            client
                .write_thread(&row, "THREAD1", &ThreadAction::Resolve(true))
                .is_err()
        );
        assert_eq!(client.runner.calls.borrow().len(), 1);
    }
}

#[test]
fn reply_body_uses_stdin_not_shell_or_command_line_arguments() {
    let row = fixture().remove(0);
    let client = client(vec![
        thread_node("platform/api", true).to_string(),
        json!({"data":{"addPullRequestReviewThreadReply":{"comment":{"id":"reply1"}}}}).to_string(),
    ]);
    let text = "first line\nsecond line $(never-a-shell)";
    client
        .write_thread(&row, "THREAD1", &ThreadAction::Reply(text.into()))
        .unwrap();
    let calls = client.runner.calls.borrow();
    assert!(!calls[1].0.iter().any(|s| s.contains(text)));
    assert_eq!(calls[1].1.as_ref().unwrap()["variables"]["body"], text);
}

#[test]
fn old_search_response_cannot_replace_new_search_results() {
    let mut app = Dashboard::new(options());
    app.search = "new query".into();
    app.switch(Scope::Search);
    let (tx, rx) = mpsc::channel();
    app.pending = Some(rx);
    tx.send(Completed::Page {
        scope: Scope::Search,
        replace: true,
        search: "old query".into(),
        result: Ok(batch(fixture())),
    })
    .unwrap();
    app.poll();
    assert!(app.queue().rows.is_empty());
    assert!(app.queue().attempted_at.is_none());
}

#[test]
fn failed_refresh_preserves_rows_filter_selection_and_loaded_timestamp() {
    let mut app = Dashboard::new(options());
    app.queue_mut().apply(batch(fixture()), true);
    app.queue_mut().filter = "alice".into();
    app.queue_mut().cursor = 1;
    app.queue_mut().attempted_at = Some(Instant::now());
    let before = app.queue().selected().unwrap().key();
    let loaded = app.queue().loaded_at;
    let (tx, rx) = mpsc::channel();
    app.pending = Some(rx);
    tx.send(Completed::Page {
        scope: Scope::Inbox,
        replace: true,
        search: String::new(),
        result: Err(anyhow::anyhow!("network failure")),
    })
    .unwrap();
    app.poll();
    assert_eq!(app.queue().selected().unwrap().key(), before);
    assert_eq!(app.queue().filter, "alice");
    assert_eq!(app.queue().loaded_at, loaded);
    assert_eq!(app.queue().error.as_deref(), Some("network failure"));
}

#[test]
fn dashboard_resizes_without_panics_and_colors_diff_counts() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    for (width, height) in [
        (160, 42),
        (135, 25),
        (100, 30),
        (80, 24),
        (50, 16),
        (24, 8),
        (1, 1),
        (0, 0),
    ] {
        let mut app = Dashboard::new(options());
        app.queue_mut().apply(batch(fixture()), true);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| render::draw(frame, &mut app, &theme))
            .unwrap();
        if width >= 80 {
            let text: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect();
            for fragment in ["api#1", "+142", "-27", "fix/drafts", "! ✓"] {
                assert!(text.contains(fragment), "{width}x{height}: {fragment}");
            }
            let cell = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .find(|c| c.symbol() == "+")
                .unwrap();
            assert_eq!(cell.fg, theme.diff_add);
            assert_eq!(cell.bg, theme.bg_highlight);
        }
    }
}

#[test]
fn threads_refuse_incomplete_or_silently_truncated_discussions() {
    let row = fixture().remove(0);
    for value in [
        json!({"data":{"repository":{"pullRequest":{}}}}),
        json!({"data":{"repository":{"pullRequest":{"reviewThreads":{"pageInfo":{"hasNextPage":false},"nodes":[{"comments":{"pageInfo":{"hasNextPage":true}}}]}}}}}),
    ] {
        let client = client(vec![value.to_string()]);
        assert!(client.threads(&row).is_err());
    }
}

#[test]
fn unavailable_merge_methods_and_drafts_cannot_open_merge_confirmation() {
    let mut row = fixture().remove(0);
    row.repository.squash_merge_allowed = false;
    assert!(!Action::Merge.allowed(&row));
    assert!(Action::MergeCommit.allowed(&row));
    row.is_draft = true;
    assert!(!Action::MergeCommit.allowed(&row));
    assert!(!Action::Rebase.allowed(&row));
    assert!(Action::Close.allowed(&row));
}

#[test]
fn remote_terminal_control_sequences_are_not_rendered() {
    let mut app = Dashboard::new(options());
    let mut rows = fixture();
    rows[0].title = "unsafe\u{1b}]52;clipboard".into();
    rows[0].body = "text\n\u{1b}[2Jnot a terminal command".into();
    app.queue_mut().apply(batch(rows), true);
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut terminal = Terminal::new(TestBackend::new(160, 42)).unwrap();
    terminal
        .draw(|frame| render::draw(frame, &mut app, &theme))
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(!text.contains('\u{1b}'));
    assert!(text.contains("not a terminal command"));
}

#[test]
fn detail_sections_use_shared_theme_roles_and_keep_all_metadata() {
    use ratatui::style::Modifier;
    for palette in [
        ThemeArg::CatppuccinFrappe,
        ThemeArg::CatppuccinLatte,
        ThemeArg::Dark,
    ] {
        let theme = resolve_theme(palette);
        let row = fixture().remove(0);
        let lines = render::details_lines(&row, &theme, 54, true, Some("alice"));
        let find = |needle: &str| {
            lines
                .iter()
                .flat_map(|l| &l.spans)
                .find(|s| s.content.contains(needle))
                .unwrap()
                .style
        };
        assert_eq!(find("+142").fg, Some(theme.diff_add));
        assert_eq!(find("-27").fg, Some(theme.diff_del));
        assert_eq!(find("✓ checks passed").fg, Some(theme.diff_add));
        assert_eq!(find("✓ checks passed").bg, Some(theme.diff_add_bg));
        assert_eq!(find("! review required").fg, Some(theme.message_warning_fg));
        assert_eq!(find("! review required").bg, Some(theme.message_warning_bg));
        assert_eq!(find("fix/drafts").fg, Some(theme.branch_name));
        assert_eq!(find("CHANGES").fg, Some(theme.border_focused));
        assert!(find("CHANGES").add_modifier.contains(Modifier::BOLD));
        assert!(find(&row.title).add_modifier.contains(Modifier::BOLD));
        assert_eq!(find("Created").fg, Some(theme.fg_secondary));
        assert_eq!(find("bug").bg, Some(theme.bg_highlight));
        let text = lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        for value in [
            "STATUS",
            "ACTIVITY",
            "LABELS",
            "DESCRIPTION",
            "REVISION",
            "Created",
            "Updated",
            "Commit",
            "main",
            &row.head_ref_oid,
        ] {
            assert!(text.contains(value), "missing detail: {value}");
        }
        assert!(
            text.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .contains(&row.body)
        );
    }
}

#[test]
fn detail_badges_distinguish_failures_pending_and_unknown_without_relying_on_color() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut row = fixture().remove(0);
    row.review_decision = Some("CHANGES_REQUESTED".into());
    row.commits.nodes[0]
        .commit
        .status_check_rollup
        .as_mut()
        .unwrap()
        .state = "FAILURE".into();
    row.mergeable = "CONFLICTING".into();
    row.is_draft = true;
    let lines = render::details_lines(&row, &theme, 54, true, Some("alice"));
    for value in ["× changes requested", "× checks failed", "× conflicting"] {
        let span = lines
            .iter()
            .flat_map(|l| &l.spans)
            .find(|s| s.content.contains(value))
            .unwrap();
        assert_eq!(span.style.fg, Some(theme.diff_del));
        assert_eq!(span.style.bg, Some(theme.diff_del_bg));
    }
    let draft = lines
        .iter()
        .flat_map(|l| &l.spans)
        .find(|s| s.content.contains("! DRAFT"))
        .unwrap();
    assert_eq!(draft.style.fg, Some(theme.message_warning_fg));
    row.review_decision = None;
    row.commits.nodes.clear();
    row.mergeable = "UNKNOWN".into();
    row.review_threads.nodes.clear();
    row.review_threads.page_info.has_next_page = true;
    row.labels.nodes.clear();
    row.body.clear();
    let lines = render::details_lines(&row, &theme, 54, true, Some("alice"));
    for value in [
        "· review —",
        "· checks —",
        "· unknown",
        "· 0+ open",
        "No labels",
        "No description",
    ] {
        let span = lines
            .iter()
            .flat_map(|l| &l.spans)
            .find(|s| s.content.contains(value))
            .unwrap();
        assert_eq!(span.style.fg, Some(theme.fg_secondary));
    }
}

#[test]
fn expanded_details_are_safe_at_small_sizes_with_long_unicode_or_control_characters() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut rows = fixture();
    rows[0].head_ref_name = "fix/very-long-branch-界界界界界界界界界界界界".into();
    rows[0].labels.nodes[0].name = "\u{1b}]52;not-a-control-sequence".into();
    for (width, height) in [(160, 42), (80, 24), (40, 12), (12, 6), (1, 1), (0, 0)] {
        let mut app = Dashboard::new(options());
        app.queue_mut().apply(batch(rows.clone()), true);
        app.details = true;
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|f| render::draw(f, &mut app, &theme))
            .unwrap();
        assert!(
            terminal
                .backend()
                .buffer()
                .content
                .iter()
                .all(|c| !c.symbol().contains('\u{1b}'))
        );
    }
}

#[test]
fn compact_status_rows_keep_semantic_colors_and_selection_fill() {
    for palette in [
        ThemeArg::CatppuccinFrappe,
        ThemeArg::CatppuccinLatte,
        ThemeArg::Dark,
    ] {
        let theme = resolve_theme(palette);
        let row = fixture().remove(0);
        let style = ratatui::style::Style::default().bg(theme.bg_highlight);
        let line = render::compact_row(&row, &theme, 100, style);
        for (needle, color) in [
            ("fix/drafts", theme.branch_name),
            ("main", theme.border_focused),
            ("!", theme.pending),
            ("✓", theme.diff_add),
            ("1\u{25cf}", theme.pending),
        ] {
            let span = line
                .spans
                .iter()
                .find(|s| s.content.contains(needle))
                .unwrap();
            assert_eq!(span.style.fg, Some(color));
            assert_eq!(span.style.bg, Some(theme.bg_highlight));
        }
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(!text.contains("checks passed") && !text.contains("team/platform"));
        assert!(!text.contains("reviewers") && !text.contains("thread"));
    }
}

#[test]
fn compact_status_handles_failures_unknowns_and_truncated_connections() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut row = fixture().remove(0);
    row.review_decision = Some("CHANGES_REQUESTED".into());
    row.commits.nodes[0]
        .commit
        .status_check_rollup
        .as_mut()
        .unwrap()
        .state = "FAILURE".into();
    row.review_requests
        .as_mut()
        .unwrap()
        .page_info
        .has_next_page = true;
    let line = render::compact_row(&row, &theme, 100, Default::default());
    for needle in ["×", "×"] {
        assert_eq!(
            line.spans
                .iter()
                .find(|s| s.content.contains(needle))
                .unwrap()
                .style
                .fg,
            Some(theme.diff_del)
        );
    }
    row.review_requests = None;
    row.review_decision = None;
    row.commits.nodes.clear();
    let line = render::compact_row(&row, &theme, 100, Default::default());
    for needle in ["—", "—"] {
        assert!(line.spans.iter().any(|s| s.content.contains(needle)));
    }
}

#[test]
fn reviewer_preview_names_users_teams_unknowns_and_more_without_controls() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut row = fixture().remove(0);
    let requests = row.review_requests.as_mut().unwrap();
    requests.nodes[0].requested_reviewer.as_mut().unwrap().login = Some("bob\x1b".into());
    requests.nodes.push(model::ReviewRequest {
        requested_reviewer: None,
    });
    requests.page_info.has_next_page = true;
    let text: String = render::details_lines(&row, &theme, 80, true, Some("alice"))
        .iter()
        .flat_map(|l| &l.spans)
        .map(|s| s.content.as_ref())
        .collect();
    for needle in [
        "@bob",
        "@platform/reviewers",
        "unavailable reviewer",
        "+ more",
    ] {
        assert!(text.contains(needle));
    }
    assert!(!text.contains('\x1b'));
}

#[test]
fn long_branch_pairs_preserve_both_ends_arrow_and_graphemes() {
    use unicode_width::UnicodeWidthStr;
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut row = fixture().remove(0);
    row.head_ref_name = "fix/界界👩‍💻very-long-branch".repeat(5);
    row.base_ref_name = "release/long-base".repeat(5);
    for width in [20, 40, 80] {
        let spans = render::branch_pair(&row, &theme, width, Default::default());
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text.width(), width);
        assert!(text.contains('→'));
        assert!(spans.iter().any(|s| s.content.starts_with("fix/")));
        assert!(spans.iter().any(|s| s.content.starts_with("release")) || width == 20);
    }
}

#[test]
fn dashboard_preview_toggle_preserves_selection_and_row_statuses() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut app = Dashboard::new(options());
    app.queue_mut().apply(batch(fixture()), true);
    let key = app.queue().selected().unwrap().key();
    app.preview = false;
    let mut terminal = Terminal::new(TestBackend::new(160, 42)).unwrap();
    terminal
        .draw(|f| render::draw(f, &mut app, &theme))
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(!text.contains("CHANGES"));
    assert!(text.contains("! ✓"));
    assert_eq!(app.queue().selected().unwrap().key(), key);
}

#[test]
fn hierarchy_uses_bold_titles_without_empty_chrome_rows() {
    use ratatui::style::Modifier;
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let mut app = Dashboard::new(options());
    app.queue_mut().apply(batch(fixture()), true);
    let mut terminal = Terminal::new(TestBackend::new(160, 42)).unwrap();
    terminal
        .draw(|f| render::draw(f, &mut app, &theme))
        .unwrap();
    let buf = terminal.backend().buffer();
    assert!(
        buf.content[..160]
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .contains("tuicr")
    );
    for (title, bold) in [
        ("Preserve draft comments", true),
        ("Add greeting and tweak README", true),
    ] {
        let row = (0..42)
            .find(|y| {
                (0..160)
                    .map(|x| buf[(x, *y)].symbol())
                    .collect::<String>()
                    .contains(title)
            })
            .unwrap();
        let x = (0..160)
            .find(|x| buf[(*x, row)].symbol() == &title[..1])
            .unwrap();
        assert_eq!(buf[(x, row)].modifier.contains(Modifier::BOLD), bold);
    }
}

#[test]
fn preview_omits_repeated_identity_but_expanded_details_keep_it() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let row = fixture().remove(0);
    for identity in [true, false] {
        let lines = render::details_lines(&row, &theme, 54, identity, Some("alice"));
        let shown: String = lines
            .iter()
            .flat_map(|l| &l.spans)
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(shown.contains(&row.title), identity);
        assert!(shown.contains("CHANGES") && shown.contains("Reviewers"));
    }
}

#[test]
fn row_repo_color_distinguishes_authenticated_author_not_repository_owner() {
    let theme = resolve_theme(ThemeArg::CatppuccinFrappe);
    let row = fixture().remove(0);
    for (viewer, expected) in [
        (Some("ALICE"), theme.comment_note),
        (Some("bob"), theme.file_renamed),
        (None, theme.fg_secondary),
    ] {
        for selected in [true, false] {
            let bg = if selected {
                theme.bg_highlight
            } else {
                theme.panel_bg
            };
            let spans = render::row_identity(
                &row,
                "api#1",
                viewer,
                80,
                &theme,
                ratatui::style::Style::default().bg(bg),
                "▸",
            );
            let repo = spans.iter().find(|s| s.content == "api#1").unwrap();
            assert_eq!(repo.style.fg, Some(expected));
            assert_eq!(repo.style.bg, Some(bg));
            let author = spans.iter().find(|s| s.content == "@alice").unwrap();
            assert_eq!(
                author.style.fg,
                Some(crate::ui::metadata::username_color("alice", &theme))
            );
        }
    }
}

#[test]
fn short_repo_labels_keep_ambiguous_names_qualified_and_identity_unchanged() {
    let row = fixture().remove(0);
    assert_eq!(render::row_label(&row, &[&row]), "api#1");
    let mut other = row.clone();
    other.repository.name_with_owner = "other/api".into();
    assert_eq!(render::row_label(&row, &[&row, &other]), "platform/api#1");
    assert_eq!(
        row.url("github.com"),
        "https://github.com/platform/api/pull/1"
    );
    assert!(row.matches("platform/api"));
}

#[test]
fn authenticated_viewer_metadata_is_kept_with_the_queue() {
    let client = client(vec![response(&fixture())]);
    let loaded = client.load(&[Source::new("is:pr".into())]).unwrap();
    assert_eq!(loaded.viewer.as_deref(), Some("alice"));
    let mut queue = Queue::default();
    queue.apply(loaded, true);
    let mut more = batch(fixture());
    more.viewer = None;
    queue.apply(more, false);
    assert_eq!(queue.viewer.as_deref(), Some("alice"));
}

#[test]
fn inbox_disk_cache_round_trips_rows_and_ignores_missing_or_corrupt_files() {
    let dir = std::env::temp_dir().join(format!("tuicr-inbox-cache-test-{}", std::process::id()));
    let file = dir.join("inbox").join("github.com.json");
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = Dashboard::new(options());
    assert!(!super::cache::restore_from(&mut app, &file));
    app.queue_mut().apply(batch(fixture()), true);
    super::cache::persist_to(&app, &file);
    let mut restarted = Dashboard::new(options());
    assert!(super::cache::restore_from(&mut restarted, &file));
    let queue = restarted.queue();
    assert_eq!(queue.rows.len(), 3);
    assert_eq!(queue.rows[0].title, "Preserve draft comments");
    assert_eq!(queue.viewer.as_deref(), Some("alice"));
    assert!(queue.loaded_at.is_some());
    assert!(restarted.message.contains("cached"));
    let global_cache = std::fs::read(&file).unwrap();
    let mut scoped = Dashboard::new(options());
    scoped.options.repo_scoped = true;
    scoped.repo = Some(ForgeRepository::github("ghe.example.com", "octo", "demo"));
    assert!(!super::cache::restore_from(&mut scoped, &file));
    assert!(scoped.queue().rows.is_empty());
    scoped.queue_mut().apply(batch(fixture()), true);
    super::cache::persist_to(&scoped, &file);
    assert_eq!(std::fs::read(&file).unwrap(), global_cache);
    // A corrupt cache file is a silent no-op, never a panic or stale state.
    std::fs::write(&file, b"not json").unwrap();
    let mut fresh = Dashboard::new(options());
    assert!(!super::cache::restore_from(&mut fresh, &file));
    assert!(fresh.queue().rows.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn checkout_scope_constrains_every_personal_query_and_search() {
    for scope in Scope::TABS.into_iter().chain([Scope::Search]) {
        let queries = scope.queries(None, "is:open label:bug", Some("octo/demo"));
        assert!(!queries.is_empty());
        assert!(queries.iter().all(|q| q.ends_with(" repo:octo/demo")));
    }
}

#[test]
fn scoped_results_never_display_other_repositories_even_for_native_search() {
    let mut app = Dashboard::new(options());
    app.options.repo_scoped = true;
    app.repo = Some(ForgeRepository::github("ghe.example.com", "OCTO", "DEMO"));
    app.switch(Scope::Search);
    app.search = "repo:platform/api".into();
    let (tx, rx) = mpsc::channel();
    app.pending = Some(rx);
    tx.send(Completed::Page {
        scope: Scope::Search,
        replace: true,
        search: app.search.clone(),
        result: Ok(batch(fixture())),
    })
    .unwrap();
    app.poll();
    assert_eq!(app.queue().rows.len(), 1);
    assert_eq!(app.queue().rows[0].repository.name_with_owner, "octo/demo");
}

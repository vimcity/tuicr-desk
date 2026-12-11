use std::sync::Arc;

use ratatui::{
    style::Style,
    text::{Line, Span},
};

use crate::app::App;
use crate::forge::traits::{
    PullRequestCheckStatus, PullRequestInfo, PullRequestIssueComment, PullRequestReviewStatus,
};
use crate::model::CommentType;
use crate::theme::Theme;
use crate::ui::comment_panel::{self, CommentTypePresentation};
use crate::ui::commit_row::format_relative_short;
use crate::ui::diff_view::{HEADER_RULE, cursor_indicator, cursor_indicator_spaced};
use crate::ui::metadata::{self, Tone};
use crate::ui::styles;
use crate::ui::text_utils::wrap_spans;

/// Every rendered PR-info line is prefixed with a two-column cursor indicator
/// (`cursor_indicator_spaced`), so the wrapped body has that much less room.
/// The annotation/height counters and the renderer MUST wrap
/// `build_pr_info_lines` at this same width — otherwise `line_annotations`
/// desyncs from the rendered `Vec<Line>` and cursor↔line mapping drifts for
/// every row below the panel.
pub(crate) const PR_INFO_INDICATOR_WIDTH: usize = 2;

/// Width available for wrapped PR-info content at the given viewport width.
pub(crate) fn pr_info_content_width(viewport_width: usize) -> usize {
    viewport_width
        .saturating_sub(PR_INFO_INDICATOR_WIDTH)
        .max(1)
}

pub fn pr_info_render_height(app: &App) -> usize {
    pr_info_display_lines(app).len()
}

/// The PR-info rows as displayed: the full panel, or only the title row once
/// the description is marked reviewed. Every counter of PR-info rows
/// (annotations, row heights, search) goes through this so they agree with
/// the renderer.
///
/// The full panel (markdown highlighting included) is expensive and is asked
/// for once per row by the height counters, so it is built once per
/// (width, PR metadata) and shared. `App::set_theme` drops the cache.
pub fn pr_info_display_lines(app: &App) -> Arc<Vec<Line<'static>>> {
    let Some(info) = app.pr_info.as_ref() else {
        return Arc::new(Vec::new());
    };
    if app.session.pr_description_reviewed {
        return Arc::new(vec![build_collapsed_pr_info_line(info, &app.theme)]);
    }
    let width = pr_info_content_width(app.diff_state.viewport_width);
    let mut cache = app.pr_info_rows_cache.borrow_mut();
    if let Some(hit) = cache
        .as_ref()
        .filter(|hit| hit.width == width && hit.info == *info)
    {
        return Arc::clone(&hit.rows);
    }
    let rows = Arc::new(build_pr_info_lines(info, width, &app.theme));
    *cache = Some(PrInfoRowsCache {
        width,
        info: info.clone(),
        rows: Arc::clone(&rows),
    });
    rows
}

/// Memoised output of `pr_info_display_lines`, keyed on width and PR metadata.
pub(crate) struct PrInfoRowsCache {
    width: usize,
    info: PullRequestInfo,
    rows: Arc<Vec<Line<'static>>>,
}

/// Single row a reviewed PR description collapses to. The `✓` mirrors the
/// mark on a reviewed file's header.
pub fn build_collapsed_pr_info_line(info: &PullRequestInfo, theme: &Theme) -> Line<'static> {
    section_header_line(
        theme,
        format!("═══ ✓ PR #{} {} ", info.details.number, info.details.title),
    )
}

pub fn issue_comments_render_height(app: &App) -> usize {
    let Some(info) = app.pr_info.as_ref() else {
        return 0;
    };
    if info.issue_comments.is_empty() {
        return 0;
    }
    let mut height = if app.is_single_file_view { 0 } else { 1 };
    for idx in 0..info.issue_comments.len() {
        height += issue_comment_display_lines(app, idx);
    }
    height
}

pub fn is_cursor_in_pr_info(app: &App) -> bool {
    pr_info_render_height(app) > 0 && app.diff_state.cursor_line < pr_info_render_height(app)
}

pub fn is_cursor_in_issue_comments(app: &App) -> bool {
    let start = app.issue_comments_start_line();
    let end = start + issue_comments_render_height(app);
    end > start && (start..end).contains(&app.diff_state.cursor_line)
}

pub fn append_pr_info_section(
    app: &App,
    lines: &mut Vec<Line<'static>>,
    line_idx: &mut usize,
    current_line_idx: usize,
) {
    for pr_line in pr_info_display_lines(app).iter() {
        let mut pr_line = pr_line.clone();
        let indicator = cursor_indicator_spaced(*line_idx, current_line_idx);
        pr_line.spans.insert(
            0,
            Span::styled(indicator, styles::current_line_indicator_style(&app.theme)),
        );
        lines.push(pr_line);
        *line_idx += 1;
    }
}

/// `visible` is the half-open logical-row range the caller is fully building
/// this frame; boxes outside it are replaced with blank placeholder rows. These
/// comments sit at the very top of the document, so for most of a review they
/// are scrolled past — and formatting them costs the same markdown pass as any
/// other comment box.
pub fn append_issue_comments_section(
    app: &App,
    lines: &mut Vec<Line<'static>>,
    line_idx: &mut usize,
    current_line_idx: usize,
    visible: (usize, usize),
) {
    let Some(info) = app.pr_info.as_ref() else {
        return;
    };
    if info.issue_comments.is_empty() {
        return;
    }

    if !app.is_single_file_view {
        let header = format!("═══ PR #{} Comments ", info.details.number);
        lines.push(Line::from(vec![
            Span::styled(
                cursor_indicator_spaced(*line_idx, current_line_idx),
                styles::current_line_indicator_style(&app.theme),
            ),
            Span::styled(header, styles::file_header_style(&app.theme)),
            Span::styled(HEADER_RULE, styles::file_header_style(&app.theme)),
        ]));
        *line_idx += 1;
    }

    let note_type = CommentType::from_id("note");
    let boxes = issue_comment_boxes(app, &note_type);
    for idx in 0..info.issue_comments.len() {
        // Derive the row count from the rendered box itself — the annotation
        // counters read the same cached lines, so the two cannot drift.
        let Some(box_lines) = boxes.get(idx) else {
            continue;
        };
        let rows = box_lines.len();
        if !crate::ui::diff_view::comment_box_visible(*line_idx, rows, visible) {
            crate::ui::diff_view::skip_comment_box(lines, line_idx, rows);
            continue;
        }
        for mut comment_line in box_lines.iter().cloned() {
            let indicator = cursor_indicator(*line_idx, current_line_idx);
            comment_line.spans.insert(
                0,
                Span::styled(indicator, styles::current_line_indicator_style(&app.theme)),
            );
            lines.push(comment_line);
            *line_idx += 1;
        }
    }
}

pub fn build_pr_info_lines(
    info: &PullRequestInfo,
    width: usize,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let content_width = width.max(1);
    let details = &info.details;

    push_section_header(
        &mut lines,
        theme,
        format!("═══ PR #{} {} ", details.number, details.title),
    );

    let body = if details.body.trim().is_empty() {
        "(no description)".to_string()
    } else {
        details.body.clone()
    };
    lines.extend(super::markdown_preview::render(theme, &body, content_width));

    push_blank(&mut lines);
    let mut status = vec![metadata::text(" Status: ", Tone::Muted, theme)];
    let state = if details.merged_at.is_some() {
        "Merged"
    } else if details.closed {
        "Closed"
    } else {
        &details.state
    };
    let state_tone = if details.merged_at.is_some() {
        Tone::Accent
    } else if details.closed {
        Tone::Muted
    } else {
        Tone::Success
    };
    status.push(metadata::text(state, state_tone, theme));
    if details.is_draft {
        status.push(metadata::text(" · Draft", Tone::Pending, theme));
    }
    if let Some(decision) = &info.review_decision {
        let tone = match decision.as_str() {
            "APPROVED" => Tone::Success,
            "CHANGES_REQUESTED" => Tone::Failure,
            "REVIEW_REQUIRED" => Tone::Pending,
            _ => Tone::Muted,
        };
        status.push(metadata::text(
            format!(" · {}", humanize_token(decision)),
            tone,
            theme,
        ));
    }
    if let Some(state) = &info.merge_state {
        let tone = match state.as_str() {
            "CLEAN" => Tone::Success,
            "DIRTY" => Tone::Failure,
            "BLOCKED" | "BEHIND" | "UNSTABLE" | "DRAFT" => Tone::Pending,
            _ => Tone::Muted,
        };
        status.push(metadata::text(
            format!(" · merge {}", humanize_token(state)),
            tone,
            theme,
        ));
    }
    if let Some(mergeable) = &info.mergeable
        && (info.merge_state.is_none() || mergeable == "CONFLICTING")
    {
        status.push(metadata::text(
            format!(" · {}", humanize_token(mergeable)),
            if mergeable == "CONFLICTING" {
                Tone::Failure
            } else {
                Tone::Muted
            },
            theme,
        ));
    }
    push_styled_wrapped(&mut lines, status, content_width);
    let mut branches = vec![
        metadata::text(" ", Tone::Accent, theme),
        Span::styled(
            clean_display(&details.head_ref_name),
            Style::default().fg(theme.branch_name),
        ),
        metadata::text(" → ", Tone::Muted, theme),
        metadata::text(&details.base_ref_name, Tone::Accent, theme),
        metadata::text(
            format!(
                " · {}",
                details.head_sha.chars().take(8).collect::<String>()
            ),
            Tone::Muted,
            theme,
        ),
    ];
    if let Some(author) = &details.author {
        branches.push(metadata::text(" · ", Tone::Muted, theme));
        branches.push(metadata::username(author, theme));
    }
    if let Some(updated) = details.updated_at {
        branches.push(metadata::text(
            format!(" · updated {}", format_relative_short(&updated)),
            Tone::Muted,
            theme,
        ));
    }
    push_styled_wrapped(&mut lines, branches, content_width);

    for (label, users, tone) in [
        (
            " Requested:",
            info.requested_reviewers.clone(),
            Tone::Pending,
        ),
        (
            " Approved:",
            reviews_by_state(&info.latest_reviews, "APPROVED"),
            Tone::Success,
        ),
        (
            " Changes requested:",
            reviews_by_state(&info.latest_reviews, "CHANGES_REQUESTED"),
            Tone::Failure,
        ),
        (
            " Commented:",
            reviews_by_state(&info.latest_reviews, "COMMENTED"),
            Tone::Muted,
        ),
    ] {
        if !users.is_empty() {
            let mut spans = vec![metadata::text(format!("{label} "), tone, theme)];
            for (i, user) in users.iter().enumerate() {
                if i > 0 {
                    spans.push(metadata::text(", ", Tone::Muted, theme));
                }
                spans.push(metadata::username(user, theme));
            }
            push_styled_wrapped(&mut lines, spans, content_width);
        }
    }
    if !info.checks.is_empty() {
        push_blank(&mut lines);
        push_styled_wrapped(
            &mut lines,
            vec![metadata::text(" Checks", Tone::Accent, theme)],
            content_width,
        );
        for check in &info.checks {
            lines.push(format_check_line(check, theme));
        }
    }

    lines
}

/// Rendered issue-comment boxes, shared by the annotation counters and the
/// renderer so row counts and drawn lines are the same object. Cached on
/// (width, comments); `App::set_theme` drops the cache.
pub(crate) struct IssueCommentsCache {
    width: usize,
    comments: Vec<PullRequestIssueComment>,
    boxes: Arc<Vec<Vec<Line<'static>>>>,
}

pub fn issue_comment_boxes(app: &App, note_type: &CommentType) -> Arc<Vec<Vec<Line<'static>>>> {
    let Some(info) = app.pr_info.as_ref() else {
        return Arc::new(Vec::new());
    };
    if info.issue_comments.is_empty() {
        return Arc::new(Vec::new());
    }
    // One column stays for the per-line cursor indicator the renderer prepends.
    let width = app.diff_state.viewport_width.saturating_sub(1);
    let mut cache = app.issue_comments_cache.borrow_mut();
    if let Some(hit) = cache
        .as_ref()
        .filter(|hit| hit.width == width && hit.comments == info.issue_comments)
    {
        return Arc::clone(&hit.boxes);
    }
    let presentation = CommentTypePresentation {
        label: app.comment_type_label(note_type),
        color: app.comment_type_color(note_type),
    };
    let boxes = Arc::new(
        info.issue_comments
            .iter()
            .map(|comment| {
                comment_panel::format_rendered_comment_lines(
                    &app.theme,
                    presentation.clone(),
                    &comment.body,
                    width,
                    comment.author.as_deref(),
                )
            })
            .collect(),
    );
    *cache = Some(IssueCommentsCache {
        width,
        comments: info.issue_comments.clone(),
        boxes: Arc::clone(&boxes),
    });
    boxes
}

pub fn issue_comment_display_lines(app: &App, idx: usize) -> usize {
    let note_type = CommentType::from_id("note");
    issue_comment_boxes(app, &note_type)
        .get(idx)
        .map_or(0, Vec::len)
}

fn push_section_header(lines: &mut Vec<Line<'static>>, theme: &Theme, title: String) {
    lines.push(section_header_line(theme, title));
}

fn section_header_line(theme: &Theme, title: String) -> Line<'static> {
    Line::from(vec![
        Span::styled(title, styles::file_header_style(theme)),
        Span::styled(HEADER_RULE, styles::file_header_style(theme)),
    ])
}

fn push_styled_wrapped(lines: &mut Vec<Line<'static>>, spans: Vec<Span<'static>>, width: usize) {
    lines.extend(wrap_spans(&spans, width.max(1)).into_iter().map(Line::from));
}

fn clean_display(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).collect()
}

fn push_blank(lines: &mut Vec<Line<'static>>) {
    if lines.last().is_some_and(|line| !line.spans.is_empty()) {
        lines.push(Line::default());
    }
}

fn format_check_line(check: &PullRequestCheckStatus, theme: &Theme) -> Line<'static> {
    // The summary stays one span; the outer wrap pass breaks the row.
    let summary = format!("{} {}", check_glyph(check), format_check_summary(check));
    let tone = match check_glyph(check) {
        "✓" => Tone::Success,
        "✗" => Tone::Failure,
        "○" => Tone::Pending,
        _ => Tone::Muted,
    };
    let mut spans = vec![metadata::text(summary, tone, theme)];
    if let Some(url) = check.url.as_deref().filter(|url| !url.is_empty()) {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(url.to_string(), styles::dim_style(theme)));
    }
    Line::from(spans)
}

fn humanize_token(token: &str) -> String {
    token
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().chain(chars).collect(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn reviews_by_state(reviews: &[PullRequestReviewStatus], state: &str) -> Vec<String> {
    reviews
        .iter()
        .filter(|review| review.state == state)
        .filter_map(|review| review.author.clone())
        .collect()
}

fn check_glyph(check: &PullRequestCheckStatus) -> &'static str {
    let outcome = check
        .conclusion
        .as_deref()
        .filter(|s| !s.is_empty())
        .or(check.status.as_deref())
        .unwrap_or("");
    match outcome {
        "SUCCESS" => "✓",
        "FAILURE" | "ERROR" | "TIMED_OUT" | "ACTION_REQUIRED" => "✗",
        "PENDING" | "IN_PROGRESS" | "QUEUED" | "WAITING" => "○",
        _ => "·",
    }
}

fn format_check_summary(check: &PullRequestCheckStatus) -> String {
    let mut parts = vec![check.name.clone()];
    if let Some(outcome) = check
        .conclusion
        .as_ref()
        .filter(|s| !s.is_empty())
        .or(check.status.as_ref())
    {
        parts.push(humanize_token(outcome));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::traits::{ForgeRepository, PullRequestDetails};
    use crate::theme::Theme;

    fn sample_info() -> PullRequestInfo {
        PullRequestInfo {
            details: PullRequestDetails {
                repository: ForgeRepository::github("github.com", "owner", "repo"),
                number: 42,
                title: "Add panel".to_string(),
                url: "https://github.com/owner/repo/pull/42".to_string(),
                state: "OPEN".to_string(),
                is_draft: false,
                author: Some("alice".to_string()),
                head_ref_name: "feature".to_string(),
                base_ref_name: "main".to_string(),
                head_sha: "abc1234567890".to_string(),
                base_sha: "def0987654321".to_string(),
                body: "Ship the panel".to_string(),
                updated_at: None,
                closed: false,
                merged_at: None,
                diff_start_sha: None,
            },
            review_decision: Some("REVIEW_REQUIRED".to_string()),
            mergeable: Some("MERGEABLE".to_string()),
            merge_state: Some("BLOCKED".to_string()),
            requested_reviewers: vec!["bob".to_string()],
            latest_reviews: vec![PullRequestReviewStatus {
                author: Some("carol".to_string()),
                state: "APPROVED".to_string(),
                submitted_at: None,
            }],
            checks: vec![PullRequestCheckStatus {
                name: "build".to_string(),
                status: Some("COMPLETED".to_string()),
                conclusion: Some("SUCCESS".to_string()),
                url: Some("https://github.com/owner/repo/actions/runs/1".to_string()),
            }],
            issue_comments: vec![PullRequestIssueComment {
                author: Some("dave".to_string()),
                body: "Looks good".to_string(),
                url: Some("https://github.com/owner/repo/pull/42#issuecomment-1".to_string()),
                created_at: None,
            }],
        }
    }

    #[test]
    fn should_build_title_and_status_sections() {
        let lines = build_pr_info_lines(&sample_info(), 80, &Theme::dark());
        let rendered = lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>();
        assert!(
            rendered
                .iter()
                .any(|line| line.contains("PR #42 Add panel"))
        );
        assert!(rendered.iter().any(|line| line.contains("Ship the panel")));
        assert!(!rendered.iter().any(|line| line.contains("PR #42 Status")));
        assert!(rendered.iter().any(|line| line.contains("Status: OPEN")));
        assert!(
            rendered
                .iter()
                .any(|line| { line.contains("https://github.com/owner/repo/actions/runs/1") })
        );
    }

    #[test]
    fn should_keep_check_summary_spaces_when_narrow() {
        let mut info = sample_info();
        info.checks[0].name = "build and test linux".to_string();
        info.checks[0].url = None;
        let lines = build_pr_info_lines(&info, 20, &Theme::dark());
        let check = lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .find(|text| text.contains("build and test"))
            .expect("check row");
        assert_eq!(check, "✓ build and test linux · SUCCESS");
    }

    fn wrapped_metadata(text: &str, width: usize) -> Vec<String> {
        let mut lines = Vec::new();
        push_styled_wrapped(&mut lines, vec![Span::raw(text.to_string())], width);
        lines
            .into_iter()
            .map(|l| {
                l.spans
                    .into_iter()
                    .map(|s| s.content.into_owned())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn should_wrap_long_tokens_at_grapheme_boundaries() {
        assert_eq!(
            wrapped_metadata("日本語👩‍💻末 → main", 5),
            vec!["日本", "語👩‍💻", "末 →", "main"]
        );
    }

    #[test]
    fn should_wrap_text_by_display_width() {
        // Two 3-char CJK words are 6 cells each: 13 cells cannot fit in 7.
        assert_eq!(
            wrapped_metadata("日本語 日本語", 7),
            vec!["日本語", "日本語"]
        );
    }

    #[test]
    fn should_render_pr_description_markdown() {
        let mut info = sample_info();
        info.details.body = "plain `code` plain".to_string();
        let lines = build_pr_info_lines(&info, 80, &Theme::dark());
        let description = &lines[1];

        assert_eq!(
            description
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>(),
            " plain  code  plain"
        );
        assert!(
            description.spans.len() > 1,
            "expected markdown description to be highlighted into multiple spans"
        );

        info.details.body = "plain description".to_string();
        let lines = build_pr_info_lines(&info, 80, &Theme::dark());
        let description = &lines[1];

        assert_eq!(
            description
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
                .trim(),
            info.details.body
        );
    }
    #[test]
    fn pr_metadata_uses_semantic_colors_without_duplicate_headings_or_check_state() {
        let theme = Theme::catppuccin_frappe();
        let info = sample_info();
        let lines = build_pr_info_lines(&info, 120, &theme);
        let spans: Vec<_> = lines.iter().flat_map(|l| &l.spans).collect();
        for (needle, color) in [
            ("REVIEW REQUIRED", theme.pending),
            ("feature", theme.branch_name),
            ("Requested:", theme.pending),
            ("Approved:", theme.diff_add),
            ("@bob", metadata::username_color("bob", &theme)),
            ("@carol", metadata::username_color("carol", &theme)),
            ("✓ build", theme.diff_add),
        ] {
            assert_eq!(
                spans
                    .iter()
                    .find(|s| s.content.contains(needle))
                    .unwrap()
                    .style
                    .fg,
                Some(color)
            );
        }
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(!text.contains("PR #42 Status"));
        assert!(!text.contains("COMPLETED · SUCCESS"));
    }

    #[test]
    fn description_markdown_has_visible_heading_emphasis_and_link_styles() {
        use ratatui::style::Modifier;
        let theme = Theme::catppuccin_frappe();
        let lines = comment_panel::markdown_body_lines(
            &theme,
            "# Heading\n**bold** *italic* [link](https://example.com)\n`inline`",
            100,
        );
        for (needle, modifier) in [
            ("Heading", Modifier::BOLD | Modifier::UNDERLINED),
            ("bold", Modifier::BOLD),
            ("italic", Modifier::ITALIC),
            ("link", Modifier::UNDERLINED),
        ] {
            assert!(
                lines
                    .iter()
                    .flat_map(|l| &l.spans)
                    .find(|s| s.content.contains(needle))
                    .unwrap()
                    .style
                    .add_modifier
                    .contains(modifier)
            );
        }
    }
}

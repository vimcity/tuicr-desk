use super::{
    Dashboard, Prompt,
    model::{Row, Scope},
};
use crate::{theme::Theme, ui::commit_row::format_relative_short};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Padding, Paragraph, Wrap},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::ui::metadata::{self, Tone};

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}
fn multiline(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}
fn fit(text: &str, width: usize) -> String {
    let text = clean(text);
    let mut result = String::new();
    let mut used = 0;
    for c in text.graphemes(true) {
        let w = c.width();
        if used + w > width {
            break;
        }
        result.push_str(c);
        used += w;
    }
    result.push_str(&" ".repeat(width.saturating_sub(used)));
    result
}
fn panel(title: &str, theme: &Theme) -> Block<'static> {
    Block::default()
        .title(Line::from(Span::styled(
            format!(" {title} "),
            Style::default()
                .fg(theme.fg_secondary)
                .add_modifier(Modifier::BOLD),
        )))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border_unfocused))
}

pub(super) fn draw(frame: &mut Frame, app: &mut Dashboard, theme: &Theme) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(theme.panel_bg).fg(theme.fg_primary)),
        area,
    );
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(area);
    let mut header = vec![Span::styled(
        "  tuicr    ",
        Style::default()
            .fg(theme.border_focused)
            .add_modifier(Modifier::BOLD),
    )];
    for (i, scope) in app.tabs().iter().enumerate() {
        let style = if *scope == app.scope {
            Style::default()
                .fg(theme.fg_primary)
                .bg(theme.bg_highlight)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.fg_dim)
        };
        // The repo scope names its project; the personal scopes keep their
        // fixed labels.
        let label = if *scope == Scope::Repo {
            app.repo
                .as_ref()
                .map(|r| r.slug())
                .unwrap_or_else(|| "Repo".into())
        } else {
            scope.label().to_string()
        };
        header.push(Span::styled(format!("  {} {}  ", i + 1, label), style));
    }
    if app.scope == Scope::Search {
        header.push(Span::styled(
            " Search ",
            Style::default().fg(theme.border_focused),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(header)), layout[0]);
    let queue = app.queue();
    let age = queue
        .loaded_at
        .map(|t| format!("{}s ago", t.elapsed().as_secs()))
        .unwrap_or_else(|| "not loaded".into());
    let filter = if queue.filter.is_empty() {
        String::new()
    } else {
        format!(" · /{}", queue.filter)
    };
    let busy = if app.pending.is_some() {
        " · fetching…"
    } else {
        ""
    };
    let context = match app.scope {
        Scope::Search => format!(" · {}", app.search),
        Scope::Repo => app
            .repo
            .as_ref()
            .map(|r| format!(" · repo:{}", r.slug()))
            .unwrap_or_default(),
        _ if app.options.repo_scoped => app
            .repo
            .as_ref()
            .map(|r| format!(" · repo:{}", r.slug()))
            .unwrap_or_default(),
        _ => String::new(),
    };
    let shown = queue.visible().len();
    let mut context_line = vec![
        metadata::text(
            format!(
                "  {}{}    ",
                app.options.host,
                app.options
                    .org
                    .as_ref()
                    .map(|o| format!(" / {o}"))
                    .unwrap_or_default()
            ),
            Tone::Muted,
            theme,
        ),
        metadata::text(shown.to_string(), Tone::Primary, theme).add_modifier(Modifier::BOLD),
        metadata::text(" shown", Tone::Muted, theme),
    ];
    if shown != queue.rows.len() || queue.has_more() {
        context_line.push(metadata::text(
            format!(" / {} loaded", queue.rows.len()),
            Tone::Muted,
            theme,
        ));
    }
    context_line.push(metadata::text(
        format!("{filter}{busy}{context}"),
        Tone::Accent,
        theme,
    ));
    frame.render_widget(Paragraph::new(Line::from(context_line)), layout[1]);
    let body = layout[2];
    if body.width >= 135 && app.preview && !app.details {
        let panes = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(65), Constraint::Percentage(35)])
            .split(body);
        list(frame, app, theme, panes[0]);
        let identity = app
            .queue()
            .selected()
            .is_some_and(|r| clean(&r.title).width() > panes[0].width.saturating_sub(6) as usize);
        details(
            frame,
            app.queue().selected(),
            app.queue().viewer.as_deref(),
            theme,
            panes[1],
            0,
            identity,
        );
    } else if app.details {
        details(
            frame,
            app.queue().selected(),
            app.queue().viewer.as_deref(),
            theme,
            body,
            app.detail_scroll,
            true,
        );
    } else {
        list(frame, app, theme, body);
    }
    let queue = app.queue();
    let status = match &app.prompt {
        Some(Prompt::Filter(buf)) => format!(" /{buf}▏  Enter apply · Esc cancel · Ctrl-u clear"),
        Some(Prompt::Reply(buf)) => {
            format!(" Reply: {buf}▏  Enter preview · Alt-Enter newline · Esc cancel")
        }
        Some(Prompt::Search(buf)) => format!(" GitHub search: {buf}▏  Enter search · Esc cancel"),
        None => queue
            .error
            .clone()
            .or_else(|| (!app.message.is_empty()).then(|| app.message.clone()))
            .unwrap_or_else(|| {
                if queue.limited {
                    " GitHub search caps each source at 1,000 matches; narrow with S".into()
                } else if queue.has_more() {
                    " n loads the next page · filters/sort apply to loaded rows".into()
                } else {
                    format!("  Refreshed {age}    {}", queue.sort.label())
                }
            }),
    };
    frame.render_widget(
        Paragraph::new(clean(&status)).style(Style::default().fg(if queue.error.is_some() {
            theme.diff_del
        } else {
            theme.fg_secondary
        })),
        layout[3],
    );
    let mut hints = vec![Span::raw("  ")];
    let keys = if area.width >= 110 {
        vec![
            ("j/k", "select"),
            ("Enter", "review"),
            ("/", "filter"),
            ("S", "search"),
            ("R", "refresh"),
            ("p", "preview"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else {
        vec![
            ("Enter", "review"),
            ("/", "filter"),
            ("S", "search"),
            ("?", "help"),
            ("q", "quit"),
        ]
    };
    for (key, label) in keys {
        hints.push(metadata::text(key, Tone::Primary, theme).add_modifier(Modifier::BOLD));
        hints.push(metadata::text(format!(" {label}    "), Tone::Muted, theme));
    }
    frame.render_widget(Paragraph::new(Line::from(hints)), layout[4]);
    if app.threads.is_some() {
        threads(frame, app, theme, body);
    }
    if let Some(confirm) = &app.thread_confirm {
        let popup = centered(body, 95, 18);
        frame.render_widget(Clear, popup);
        let body = match &confirm.action {
            super::ThreadAction::Reply(body) => body.as_str(),
            _ => "",
        };
        let text = format!(
            "{} · {}:{}\n{}\n\n{}\n\ny confirms · n/Esc cancels",
            confirm.action.label(),
            confirm.thread.path,
            confirm.thread.line.unwrap_or(0),
            confirm.row.url(&app.options.host),
            body
        );
        frame.render_widget(
            Paragraph::new(multiline(&text))
                .block(panel("Confirm thread action", theme))
                .wrap(Wrap { trim: false }),
            popup,
        );
    }
    if app.help {
        let repo_line = app
            .repo
            .as_ref()
            .map(|r| {
                format!(
                    "  5       Repo: every open PR of {} (this checkout)\n",
                    r.slug()
                )
            })
            .unwrap_or_default();
        frame.render_widget(Clear, body);
        frame.render_widget(Paragraph::new(format!("\n  Enter   Open the selected PR in tuicr; :q returns to this queue\n  1–4/Tab Inbox / Requested / Authored / Commented\n{repo_line}  /       Filter loaded rows (repo, number, author, title, branches, labels)\n  Esc     Clear filter / close details\n  S       GitHub-native search (repo:, org:, label:, is:, author:…)\n  R       Refresh current scope; keep rows on failure\n  n       Load next page\n  s       Sort: updated / smallest diff / newest / repository\n  p       Toggle side preview (wide terminals)\n  d       Toggle full details; available even in narrow terminals\n  Ctrl-D/U Scroll half a page (details when open, else the queue)\n  Status  row glyphs: review ✓ passed, ! pending, × failed, — unknown, then checks the same way; ●N open threads\n  B       Open selected PR in browser\n  t       Read threads; r reply, x resolve/reopen, R reload, Esc back\n  m       Confirm merge; choose 1 squash / 2 merge / 3 rebase\n  x       Confirm close / reopen\n  u       Confirm update branch from base\n  PgUp/Dn Page; g/G first/last loaded PR\n  Ctrl-l  Repaint terminal\n  q       Quit dashboard (after any write completes)\n\n  PR actions confirm with y and recheck the head; thread actions recheck identity/permissions.\n  No automatic mutation retries. Team-specific/Prow workflows remain external.\n\n  Any key closes help.")).block(panel("Keys", theme)).wrap(Wrap { trim: false }), body);
    }
    if let Some(confirm) = &app.confirm {
        let popup = centered(body, 85, 11);
        frame.render_widget(Clear, popup);
        frame.render_widget(Paragraph::new(format!("\n {}\n {}\n Head: {}\n 1 squash · 2 merge commit · 3 rebase (if enabled)\n\n Fresh state/head will be checked before sending.\n y confirms · n/Esc cancels", confirm.action.label(), confirm.row.url(&app.options.host), confirm.row.head_ref_oid)).block(panel("Confirm GitHub action", theme)).wrap(Wrap { trim: false }), popup);
    }
}

fn list(frame: &mut Frame, app: &mut Dashboard, theme: &Theme, area: Rect) {
    let block = panel("Pull requests", theme).padding(Padding::horizontal(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let row_height = if inner.height >= 8 { 4 } else { 2 };
    let viewport = (inner.height as usize / row_height).max(1);
    app.viewport = viewport;
    let queue = app.queue_mut();
    queue.clamp();
    if queue.cursor < queue.scroll {
        queue.scroll = queue.cursor;
    } else if queue.cursor >= queue.scroll + viewport {
        queue.scroll = queue.cursor + 1 - viewport;
    }
    let rows = queue.visible();
    if rows.is_empty() {
        let hint = if queue.loaded_at.is_none() && queue.error.is_none() {
            " Loading your cross-repository inbox…"
        } else if !queue.filter.is_empty() {
            " No loaded PRs match /filter · Esc clears it"
        } else {
            " No pull requests in this scope · S searches GitHub"
        };
        frame.render_widget(
            Paragraph::new(hint).style(Style::default().fg(theme.fg_dim)),
            inner,
        );
        return;
    }
    let width = inner.width as usize;
    let mut lines = Vec::new();
    for (i, row) in rows.iter().enumerate().skip(queue.scroll).take(viewport) {
        let style = Style::default()
            .bg(if i == queue.cursor {
                theme.bg_highlight
            } else {
                theme.panel_bg
            })
            .fg(theme.fg_primary);
        let pointer = if i == queue.cursor { "▸" } else { " " };
        let updated = format_relative_short(&row.updated_at);
        let right = format!(" +{} -{} · {updated} ", row.additions, row.deletions);
        let left_width = width.saturating_sub(right.width());
        let label = row_label(row, &rows);
        let mut metadata = row_identity(
            row,
            &label,
            queue.viewer.as_deref(),
            left_width,
            theme,
            style,
            pointer,
        );
        metadata.push(Span::styled(" ", style));
        metadata.extend(metadata::diff_stats(
            row.additions,
            row.deletions,
            theme,
            style,
        ));
        metadata.push(Span::styled(
            format!(" · {updated} "),
            style.fg(theme.fg_secondary),
        ));
        lines.push(Line::from(metadata).style(style));
        lines.push(Line::from(Span::styled(
            fit(&format!("  {}", row.title), width),
            style.add_modifier(Modifier::BOLD),
        )));
        if row_height == 4 {
            lines.push(compact_row(row, theme, width, style));
            lines.push(Line::from(""));
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn row_label(row: &Row, visible: &[&Row]) -> String {
    let short = row
        .repository
        .name_with_owner
        .rsplit('/')
        .next()
        .unwrap_or(&row.repository.name_with_owner);
    if visible.iter().any(|other| {
        other.repository.name_with_owner != row.repository.name_with_owner
            && other.repository.name_with_owner.rsplit('/').next() == Some(short)
    }) {
        row.key()
    } else {
        format!("{short}#{}", row.number)
    }
}

fn repo_color(row: &Row, viewer: Option<&str>, theme: &Theme) -> ratatui::style::Color {
    match (viewer, row.author.as_ref()) {
        (Some(viewer), Some(author)) if viewer.eq_ignore_ascii_case(&author.login) => {
            theme.comment_note
        }
        (Some(_), Some(_)) => theme.file_renamed,
        _ => theme.fg_secondary,
    }
}

pub(super) fn row_identity(
    row: &Row,
    label: &str,
    viewer: Option<&str>,
    width: usize,
    theme: &Theme,
    style: Style,
    pointer: &str,
) -> Vec<Span<'static>> {
    let color = repo_color(row, viewer, theme);
    let spans = vec![
        (style, format!("{pointer} ")),
        (style.fg(color), label.to_string()),
        (style.fg(theme.fg_dim), " · ".into()),
        (
            style.fg(metadata::username_color(row.author(), theme)),
            format!("@{}", row.author()),
        ),
        (
            style.fg(theme.message_warning_fg),
            if row.is_draft {
                " [draft]".into()
            } else {
                String::new()
            },
        ),
    ];
    crate::ui::text_utils::truncate_or_pad_spans(&spans, width, style)
}

fn review_tone(row: &Row) -> Tone {
    match row.review_decision.as_deref() {
        Some("APPROVED") => Tone::Success,
        Some("CHANGES_REQUESTED") => Tone::Failure,
        Some("REVIEW_REQUIRED") => Tone::Pending,
        _ => Tone::Muted,
    }
}
fn checks_tone(row: &Row) -> Tone {
    match row
        .commits
        .nodes
        .last()
        .and_then(|n| n.commit.status_check_rollup.as_ref())
        .map(|s| s.state.as_str())
    {
        Some("SUCCESS") => Tone::Success,
        Some("FAILURE" | "ERROR") => Tone::Failure,
        Some("PENDING" | "EXPECTED") => Tone::Pending,
        _ => Tone::Muted,
    }
}
fn status_mark(tone: Tone) -> &'static str {
    match tone {
        Tone::Success => "✓",
        Tone::Failure => "×",
        Tone::Pending => "!",
        _ => "—",
    }
}
fn ellipsis(value: &str, width: usize) -> String {
    let value = clean(value);
    if width == 0 {
        String::new()
    } else if value.width() > width {
        format!("{}…", fit(&value, width - 1).trim_end())
    } else {
        value
    }
}

pub(super) fn branch_pair(
    row: &Row,
    theme: &Theme,
    width: usize,
    style: Style,
) -> Vec<Span<'static>> {
    let prefix = "   ";
    let arrow = " → ";
    if width < prefix.width() + arrow.width() {
        return vec![Span::styled(" ".repeat(width), style)];
    }
    let remaining = width - prefix.width() - arrow.width();
    let base_width = clean(&row.base_ref_name).width().min(remaining / 2).min(18);
    let mut spans = vec![
        Span::styled(prefix, style.fg(theme.branch_name)),
        Span::styled(
            ellipsis(&row.head_ref_name, remaining - base_width),
            style.fg(theme.branch_name),
        ),
        Span::styled(arrow, style.fg(theme.fg_dim)),
        Span::styled(
            ellipsis(&row.base_ref_name, base_width),
            style.fg(theme.border_focused),
        ),
    ];
    let used: usize = spans.iter().map(|s| s.content.width()).sum();
    spans.push(Span::styled(" ".repeat(width.saturating_sub(used)), style));
    spans
}

pub(super) fn compact_row(row: &Row, theme: &Theme, width: usize, style: Style) -> Line<'static> {
    let review = review_tone(row);
    let checks = checks_tone(row);
    // Bare status glyphs (review, checks) plus an open-thread marker; the
    // labelled text lives in the preview and details panes.
    let mut status = vec![metadata::text(status_mark(review), review, theme)];
    status.push(metadata::text(
        format!(" {}", status_mark(checks)),
        checks,
        theme,
    ));
    let open = row
        .review_threads
        .nodes
        .iter()
        .filter(|t| !t.is_resolved)
        .count();
    if open > 0 || row.review_threads.page_info.has_next_page {
        let count = if row.review_threads.page_info.has_next_page {
            format!("{open}+")
        } else {
            open.to_string()
        };
        let tone = if row.review_threads.nodes.iter().any(|t| !t.is_resolved) {
            Tone::Pending
        } else {
            Tone::Muted
        };
        status.push(metadata::text(format!(" {count}\u{25cf}"), tone, theme));
    }
    for span in &mut status {
        span.style = style.patch(span.style);
    }
    let status_width: usize = status.iter().map(|s| s.content.width()).sum();
    let mut spans = branch_pair(row, theme, width.saturating_sub(status_width + 1), style);
    spans.push(Span::styled(" ", style));
    spans.extend(status);
    Line::from(spans).style(style)
}

fn reviewers(row: &Row, theme: &Theme) -> Line<'static> {
    let mut spans = vec![metadata::text(" Reviewers ", Tone::Muted, theme)];
    match &row.review_requests {
        None => spans.push(metadata::text("—", Tone::Muted, theme)),
        Some(requests) => {
            for request in &requests.nodes {
                let name = request
                    .requested_reviewer
                    .as_ref()
                    .map_or_else(|| "unavailable reviewer".into(), |r| r.label());
                spans.push(metadata::username(&name, theme).bg(theme.bg_highlight));
                spans.push(Span::raw(" "));
            }
            if requests.page_info.has_next_page {
                spans.push(metadata::text("+ more", Tone::Muted, theme));
            } else if requests.nodes.is_empty() {
                spans.push(metadata::text("None requested", Tone::Muted, theme));
            }
        }
    }
    Line::from(spans)
}

fn details(
    frame: &mut Frame,
    row: Option<&Row>,
    viewer: Option<&str>,
    theme: &Theme,
    area: Rect,
    scroll: u16,
    identity: bool,
) {
    let block = panel("Details", theme).padding(Padding::horizontal(1));
    let Some(row) = row else {
        frame.render_widget(block, area);
        return;
    };
    let width = block.inner(area).width as usize;
    frame.render_widget(
        Paragraph::new(details_lines(row, theme, width, identity, viewer))
            .block(block)
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false }),
        area,
    );
}

pub(super) fn details_lines(
    row: &Row,
    theme: &Theme,
    width: usize,
    identity: bool,
    viewer: Option<&str>,
) -> Vec<Line<'static>> {
    let commit = row
        .commits
        .nodes
        .last()
        .map(|n| format_relative_short(&n.commit.committed_date))
        .unwrap_or_else(|| "—".into());
    let state = if row.is_draft { "DRAFT" } else { &row.state };
    let state_tone = match state {
        "OPEN" => Tone::Success,
        "DRAFT" => Tone::Pending,
        "MERGED" => Tone::Accent,
        _ => Tone::Muted,
    };
    let review_tone = review_tone(row);
    let checks_tone = checks_tone(row);
    let threads_tone = if row.review_threads.nodes.iter().any(|t| !t.is_resolved) {
        Tone::Pending
    } else if row.review_threads.page_info.has_next_page {
        Tone::Muted
    } else {
        Tone::Success
    };
    let merge_tone = match row.mergeable.as_str() {
        "MERGEABLE" => Tone::Success,
        "CONFLICTING" => Tone::Failure,
        _ => Tone::Muted,
    };
    let mut changes = vec![Span::raw(" ")];
    changes.extend(metadata::diff_stats(
        row.additions,
        row.deletions,
        theme,
        Style::default(),
    ));
    changes.push(metadata::text(
        format!(" · {} files", row.changed_files),
        Tone::Muted,
        theme,
    ));
    let mut lines = Vec::new();
    if identity {
        lines.push(Line::from(
            metadata::text(format!(" {}", row.key()), Tone::Primary, theme)
                .fg(repo_color(row, viewer, theme))
                .add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::from(
            metadata::text(format!(" {}", row.title), Tone::Primary, theme)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if !identity {
        lines.push(Line::from(metadata::text(
            format!(" {}", row.key()),
            Tone::Muted,
            theme,
        )));
    }
    let mut state_line = Vec::new();
    if identity {
        state_line.push(Span::raw(" "));
        state_line.push(metadata::username(row.author(), theme));
        state_line.push(Span::raw(" "));
    }
    state_line.push(metadata::badge(state, state_tone, theme));
    lines.push(Line::from(state_line));
    lines.extend([
        Line::default(),
        metadata::section("CHANGES", width, theme),
        Line::from(changes),
        metadata::field(
            "Branches",
            [
                Span::styled(" ", Style::default().fg(theme.branch_name)),
                Span::styled(
                    clean(&row.head_ref_name),
                    Style::default().fg(theme.branch_name),
                ),
                metadata::text(" → ", Tone::Muted, theme),
                Span::styled(
                    clean(&row.base_ref_name),
                    Style::default().fg(theme.border_focused),
                ),
            ],
            theme,
        ),
        Line::default(),
        metadata::section("STATUS", width, theme),
        Line::from(vec![
            Span::raw(" "),
            metadata::badge(row.review(), review_tone, theme),
            Span::raw(" "),
            metadata::badge(row.checks(), checks_tone, theme),
        ]),
        reviewers(row, theme),
        metadata::field(
            "Threads",
            [metadata::badge(&row.open_threads(), threads_tone, theme)],
            theme,
        ),
        metadata::field(
            "Merge",
            [metadata::badge(
                &row.mergeable.to_lowercase(),
                merge_tone,
                theme,
            )],
            theme,
        ),
        Line::default(),
        metadata::section("ACTIVITY", width, theme),
        metadata::field(
            "Created",
            [metadata::text(
                format_relative_short(&row.created_at),
                Tone::Primary,
                theme,
            )],
            theme,
        ),
        metadata::field(
            "Updated",
            [metadata::text(
                format_relative_short(&row.updated_at),
                Tone::Primary,
                theme,
            )],
            theme,
        ),
        metadata::field(
            "Commit",
            [metadata::text(commit, Tone::Primary, theme)],
            theme,
        ),
        Line::default(),
        metadata::section("LABELS", width, theme),
    ]);
    let mut labels = vec![Span::raw(" ")];
    for label in &row.labels.nodes {
        labels.push(metadata::chip(&label.name, theme));
        labels.push(Span::raw(" "));
    }
    if row.labels.page_info.has_next_page {
        labels.push(metadata::text("+ more", Tone::Muted, theme));
    }
    if row.labels.nodes.is_empty() && !row.labels.page_info.has_next_page {
        labels.push(metadata::text("No labels", Tone::Muted, theme));
    }
    lines.extend([
        Line::from(labels),
        Line::default(),
        metadata::section("DESCRIPTION", width, theme),
    ]);
    if row.body.trim().is_empty() {
        lines.push(Line::from(metadata::text(
            " No description",
            Tone::Muted,
            theme,
        )));
    } else {
        lines.extend(crate::ui::markdown_preview::render(
            theme,
            &multiline(&row.body),
            width,
        ));
    }
    lines.extend([
        Line::default(),
        metadata::section("REVISION", width, theme),
        metadata::field(
            "Head",
            [metadata::text(&row.head_ref_oid, Tone::Muted, theme)],
            theme,
        ),
    ]);
    lines
}
fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn threads(frame: &mut Frame, app: &mut Dashboard, theme: &Theme, area: Rect) {
    frame.render_widget(Clear, area);
    let view = app.threads.as_mut().unwrap();
    let inner_width = area.width.saturating_sub(2);
    let mut selected_row = 0;
    let mut lines = Vec::new();
    for (i, thread) in view.threads.iter().enumerate() {
        if i == view.cursor {
            selected_row = Paragraph::new(lines.clone())
                .wrap(Wrap { trim: false })
                .line_count(inner_width);
        }

        let marker = if i == view.cursor { "▸" } else { " " };
        lines.push(Line::from(format!(
            "{marker} {}:{} · {}{}",
            clean(&thread.path),
            thread.line.unwrap_or(0),
            if thread.is_resolved {
                "resolved"
            } else {
                "open"
            },
            if thread.is_outdated {
                " · outdated"
            } else {
                ""
            }
        )));
        if i == view.cursor {
            for comment in &thread.comments {
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    metadata::username(comment.author.as_deref().unwrap_or("deleted"), theme),
                ]));
                for line in comment.body.lines() {
                    lines.push(Line::from(format!("  {}", clean(line))));
                }
                lines.push(Line::from(""));
            }
        }
    }
    if lines.is_empty() {
        lines.push(Line::from(if app.pending.is_some() {
            "Loading threads…"
        } else {
            "No review threads"
        }));
    }
    let block = panel(
        &format!(
            "{} · Threads · j/k select · r reply · x resolve/reopen · R reload · Esc back",
            view.row.key()
        ),
        theme,
    );
    let inner = block.inner(area);
    let mut widget = Paragraph::new(lines).wrap(Wrap { trim: false });
    let max_scroll = widget
        .line_count(inner.width)
        .saturating_sub(inner.height as usize)
        .min(u16::MAX as usize) as u16;
    view.scroll = view.scroll.min(max_scroll);
    if selected_row > (view.scroll as usize + inner.height as usize).saturating_sub(2) {
        view.scroll = (selected_row as u16).min(max_scroll);
    }
    widget = widget.scroll((view.scroll, 0)).block(block);
    frame.render_widget(widget, area);
}

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use super::text_utils::{prefix_within_width, wrap_spans};
use crate::theme::Theme;

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

#[derive(Default)]
struct Table {
    alignments: Vec<Alignment>,
    rows: Vec<Vec<Vec<Span<'static>>>>,
    row: Vec<Vec<Span<'static>>>,
}

struct Preview<'a> {
    theme: &'a Theme,
    width: usize,
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
    styles: Vec<Style>,
    quote: usize,
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    links: Vec<(String, String)>,
    code: Option<(String, String)>,
    table: Option<Table>,
}

impl Preview<'_> {
    fn style(&self) -> Style {
        *self.styles.last().unwrap()
    }
    fn push(&mut self, text: &str) {
        let text = clean(text);
        if let Some((_, label)) = self.links.last_mut() {
            label.push_str(&text);
        }
        self.current.push(Span::styled(text, self.style()));
    }
    fn prefix(&self) -> String {
        format!(
            "{}{}",
            "│ ".repeat(self.quote.min(self.width / 4)),
            "  ".repeat(self.lists.len().min(self.width / 6))
        )
    }
    fn flush(&mut self) {
        if self.current.is_empty() {
            return;
        }
        let mut continuation = self.prefix();
        let first = if let Some(marker) = self.marker.take() {
            let base = continuation
                .strip_suffix("  ")
                .unwrap_or(&continuation)
                .to_string();
            continuation = format!("{base}{}", " ".repeat(marker.width()));
            format!("{base}{marker}")
        } else {
            continuation.clone()
        };
        let budget = self
            .width
            .saturating_sub(first.width().max(continuation.width()))
            .max(1);
        for (i, mut spans) in wrap_spans(&std::mem::take(&mut self.current), budget)
            .into_iter()
            .enumerate()
        {
            spans.insert(
                0,
                Span::styled(
                    if i == 0 {
                        first.clone()
                    } else {
                        continuation.clone()
                    },
                    Style::default().fg(if self.quote > 0 {
                        self.theme.pending
                    } else {
                        self.theme.fg_dim
                    }),
                ),
            );
            self.lines.push(Line::from(spans));
        }
    }
    fn blank(&mut self) {
        if self.lines.last().is_some_and(|l| !l.spans.is_empty()) {
            self.lines.push(Line::default());
        }
    }
    fn pop_style(&mut self) {
        if self.styles.len() > 1 {
            self.styles.pop();
        }
    }
    fn table(&mut self, table: Table) {
        let count = table.alignments.len();
        if count == 0 {
            return;
        }
        let prefix = self.prefix();
        let budget = self
            .width
            .saturating_sub(prefix.width() + count * 3 + 1)
            .max(count);
        let mut widths = vec![1; count];
        for row in &table.rows {
            for (i, cell) in row.iter().take(count).enumerate() {
                widths[i] = widths[i].max(cell.iter().map(|s| s.content.width()).sum());
            }
        }
        while widths.iter().sum::<usize>() > budget {
            let i = (0..count).max_by_key(|&i| widths[i]).unwrap();
            widths[i] -= 1;
        }
        let border = Style::default().fg(self.theme.border_unfocused);
        for (row_idx, row) in table.rows.iter().enumerate() {
            let cells: Vec<_> = (0..count)
                .map(|i| wrap_spans(row.get(i).map(Vec::as_slice).unwrap_or(&[]), widths[i]))
                .collect();
            let height = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
            for line in 0..height {
                let mut spans = vec![Span::styled(format!("{prefix}│"), border)];
                for i in 0..count {
                    let cell = cells[i].get(line).cloned().unwrap_or_default();
                    let used: usize = cell.iter().map(|s| s.content.width()).sum();
                    let padding = widths[i].saturating_sub(used);
                    let left = match table.alignments[i] {
                        Alignment::Right => padding,
                        Alignment::Center => padding / 2,
                        _ => 0,
                    };
                    spans.push(Span::raw(" ".repeat(left + 1)));
                    spans.extend(cell.into_iter().map(|s| {
                        if row_idx == 0 {
                            s.patch_style(Style::default().add_modifier(Modifier::BOLD))
                        } else {
                            s
                        }
                    }));
                    spans.push(Span::raw(" ".repeat(padding - left + 1)));
                    spans.push(Span::styled("│", border));
                }
                for spans in wrap_spans(&spans, self.width) {
                    self.lines.push(Line::from(spans));
                }
            }
            if row_idx == 0 {
                let rule = widths
                    .iter()
                    .map(|w| "─".repeat(w + 2))
                    .collect::<Vec<_>>()
                    .join("┼");
                for spans in wrap_spans(
                    &[Span::styled(format!("{prefix}├{rule}┤"), border)],
                    self.width,
                ) {
                    self.lines.push(Line::from(spans));
                }
            }
        }
        self.blank();
    }
    fn code_block(&mut self, language: &str, code: &str) {
        let prefix = self.prefix();
        let width = self.width.saturating_sub(prefix.width()).max(1);
        let border = Style::default().fg(self.theme.fg_dim);
        self.lines.push(Line::from(vec![
            Span::styled(prefix.clone(), border),
            Span::styled(
                prefix_within_width(&format!("╭─ {}", clean(language)), width).to_string(),
                border,
            ),
        ]));
        let body = code.trim_end_matches('\n');
        let source = format!("```{language}\n{body}\n```");
        let highlighted = self
            .theme
            .syntax_highlighter()
            .highlight_markdown_body(&source);
        for runs in highlighted
            .into_iter()
            .skip(1)
            .take(body.split('\n').count())
        {
            let spans: Vec<_> = runs
                .unwrap_or_default()
                .into_iter()
                .map(|(style, text)| Span::styled(text, style.bg(self.theme.bg_highlight)))
                .collect();
            for mut spans in wrap_spans(&spans, width.saturating_sub(4).max(1)) {
                let used: usize = spans.iter().map(|s| s.content.width()).sum();
                spans.insert(0, Span::styled(format!("{prefix}│ "), border));
                spans.push(Span::styled(
                    " ".repeat(width.saturating_sub(used + 2)),
                    Style::default().bg(self.theme.bg_highlight),
                ));
                self.lines.push(Line::from(spans));
            }
        }
        self.lines.push(Line::from(Span::styled(
            format!("{prefix}╰{}", "─".repeat(width.saturating_sub(1))),
            border,
        )));
        self.blank();
    }
}

/// Read-only Markdown presentation. Editing continues to use source-preserving highlighting.
pub(crate) fn render(theme: &Theme, content: &str, width: usize) -> Vec<Line<'static>> {
    if width == 0 {
        return Vec::new();
    }
    let padding = usize::from(width >= 8);
    let mut preview = Preview {
        theme,
        width: width.saturating_sub(padding * 2).max(1),
        lines: Vec::new(),
        current: Vec::new(),
        styles: vec![Style::default().fg(theme.fg_primary)],
        quote: 0,
        lists: Vec::new(),
        marker: None,
        links: Vec::new(),
        code: None,
        table: None,
    };
    let source: String = content
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect();
    let source = source.replace('\t', "    ");
    let options =
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    for event in Parser::new_ext(&source, options) {
        if preview.code.is_some() {
            match event {
                Event::Text(text) => preview.code.as_mut().unwrap().1.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    let (language, body) = preview.code.take().unwrap();
                    preview.code_block(&language, &body);
                }
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Tag::Table(alignments)) => {
                preview.flush();
                preview.table = Some(Table {
                    alignments,
                    ..Table::default()
                });
            }
            Event::End(TagEnd::TableCell) => {
                let cell = std::mem::take(&mut preview.current);
                if let Some(table) = &mut preview.table {
                    table.row.push(cell);
                }
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if let Some(table) = &mut preview.table {
                    table.rows.push(std::mem::take(&mut table.row));
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some(table) = preview.table.take() {
                    preview.table(table);
                }
            }
            Event::Start(Tag::Heading { .. }) => {
                preview.flush();
                preview.styles.push(
                    Style::default()
                        .fg(theme.file_renamed)
                        .add_modifier(Modifier::BOLD),
                );
            }
            Event::End(TagEnd::Heading(level)) => {
                preview.flush();
                preview.pop_style();
                if matches!(level, HeadingLevel::H1 | HeadingLevel::H2) {
                    preview.lines.push(Line::from(Span::styled(
                        "─".repeat(preview.width),
                        Style::default().fg(theme.border_unfocused),
                    )));
                }
                preview.blank();
            }
            Event::Start(Tag::Strong) => preview.styles.push(
                preview
                    .style()
                    .fg(theme.pending)
                    .add_modifier(Modifier::BOLD),
            ),
            Event::Start(Tag::Emphasis) => preview.styles.push(
                preview
                    .style()
                    .fg(theme.comment_suggestion)
                    .add_modifier(Modifier::ITALIC),
            ),
            Event::Start(Tag::Strikethrough) => preview.styles.push(
                preview
                    .style()
                    .fg(theme.fg_dim)
                    .add_modifier(Modifier::CROSSED_OUT),
            ),
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough) => {
                preview.pop_style()
            }
            Event::Start(Tag::BlockQuote(_)) => {
                preview.flush();
                preview.quote += 1;
                preview.styles.push(
                    preview
                        .style()
                        .fg(theme.pending)
                        .add_modifier(Modifier::ITALIC),
                );
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                preview.flush();
                preview.quote = preview.quote.saturating_sub(1);
                preview.pop_style();
                preview.blank();
            }
            Event::Start(Tag::List(start)) => {
                preview.flush();
                preview.lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                preview.flush();
                preview.lists.pop();
                if preview.lists.is_empty() {
                    preview.blank();
                }
            }
            Event::Start(Tag::Item) => {
                preview.flush();
                preview.marker = Some(match preview.lists.last_mut() {
                    Some(Some(n)) => {
                        let marker = format!("{n}. ");
                        *n += 1;
                        marker
                    }
                    _ => "• ".into(),
                });
            }
            Event::End(TagEnd::Item) => preview.flush(),
            Event::TaskListMarker(checked) => {
                preview.marker = Some(if checked { "☑ " } else { "☐ " }.into())
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                preview.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(name) => {
                        name.split_whitespace().next().unwrap_or("").to_string()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                preview.code = Some((language, String::new()));
            }
            Event::Start(Tag::Link { dest_url, .. })
            | Event::Start(Tag::Image { dest_url, .. }) => {
                preview.styles.push(
                    preview
                        .style()
                        .fg(theme.comment_note)
                        .add_modifier(Modifier::UNDERLINED),
                );
                preview.links.push((dest_url.into_string(), String::new()));
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                preview.pop_style();
                if let Some((url, label)) = preview.links.pop()
                    && url != label
                {
                    preview.current.push(Span::styled(
                        format!(" ↗ {}", clean(&url)),
                        Style::default().fg(theme.fg_dim),
                    ));
                }
            }
            Event::Code(text) => preview.current.push(Span::styled(
                format!(" {} ", clean(&text)),
                preview
                    .style()
                    .fg(theme.comment_praise)
                    .bg(theme.bg_highlight),
            )),
            Event::Text(text) => preview.push(&text),
            Event::SoftBreak => preview.push(" "),
            Event::HardBreak => preview.flush(),
            Event::End(TagEnd::Paragraph) => {
                preview.flush();
                if preview.lists.is_empty() && preview.quote == 0 {
                    preview.blank();
                }
            }
            Event::Rule => {
                preview.flush();
                preview.lines.push(Line::from(Span::styled(
                    "─".repeat(preview.width),
                    Style::default().fg(theme.border_unfocused),
                )));
                preview.blank();
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if html.trim().starts_with("<!--") {
                    continue;
                }
                let mut inside = false;
                let mut text = String::new();
                for c in html.chars() {
                    match c {
                        '<' => inside = true,
                        '>' => inside = false,
                        _ if !inside => text.push(c),
                        _ => {}
                    }
                }
                preview.push(&text);
                if html.contains("<br") {
                    preview.flush();
                }
            }
            _ => {}
        }
    }
    preview.flush();
    while preview.lines.last().is_some_and(|l| l.spans.is_empty()) {
        preview.lines.pop();
    }
    for line in &mut preview.lines {
        line.spans.insert(0, Span::raw(" ".repeat(padding)));
    }
    preview.lines
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text(lines: &[Line<'_>]) -> String {
        lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    #[test]
    fn renders_structure_without_source_markers() {
        let theme = Theme::catppuccin_frappe();
        let lines = render(
            &theme,
            "# Summary\n\n> A **strong** quote\n\n- Item with `code`\n- [x] Tested\n\n[Docs](https://example.com)",
            80,
        );
        let shown = text(&lines);
        for marker in ["# Summary", "> A", "**", "`code`", "[x]", "[Docs]("] {
            assert!(!shown.contains(marker), "{marker}");
        }
        for value in [
            "Summary",
            "│ A strong quote",
            "• Item",
            "☑ Tested",
            "Docs",
            "https://example.com",
        ] {
            assert!(shown.contains(value), "{shown}");
        }
        assert!(
            lines
                .iter()
                .flat_map(|l| &l.spans)
                .find(|s| s.content == "strong")
                .unwrap()
                .style
                .add_modifier
                .contains(Modifier::BOLD)
        );
    }
    #[test]
    fn code_blocks_keep_indentation_highlighting_and_literal_markdown() {
        let theme = Theme::catppuccin_frappe();
        let lines = render(
            &theme,
            "```rust\nfn main() {\n    let x = \"**literal**\";\n}\n```",
            60,
        );
        let shown = text(&lines);
        assert!(shown.contains("╭─ rust") && shown.contains("**literal**"));
        assert!(!shown.contains("```"));
        assert!(
            lines
                .iter()
                .flat_map(|l| &l.spans)
                .any(|s| s.style.bg == Some(theme.bg_highlight))
        );
    }
    #[test]
    fn wraps_quotes_and_preserves_unicode_and_nested_lists() {
        let theme = Theme::dark();
        let lines = render(
            &theme,
            "> Japanese 界界 and a long quoted sentence\n\n1. One\n   - Nested",
            24,
        );
        let shown = text(&lines);
        assert!(shown.contains("界界") && shown.contains("1. One") && shown.contains("• Nested"));
        assert!(
            lines
                .iter()
                .filter(|l| l.spans.iter().any(|s| s.content.contains("│")))
                .count()
                > 1
        );
        assert!(
            lines
                .iter()
                .all(|l| l.spans.iter().map(|s| s.content.width()).sum::<usize>() <= 24)
        );
    }
    #[test]
    fn sanitizes_controls_does_not_fetch_images_and_handles_small_widths() {
        for width in [0, 1, 4, 20, 80] {
            let lines = render(
                &Theme::dark(),
                "Hello &#27; world\n\n![Alt](https://example.com/image)\n\n<!-- hidden -->",
                width,
            );
            let shown = text(&lines);
            assert!(!shown.contains('\x1b'));
            assert!(!shown.contains("<!--"));
        }
    }
    #[test]
    fn wrapped_code_does_not_drop_the_rest_of_a_long_line() {
        let lines = render(
            &Theme::dark(),
            "```rust\nlet start = 123456789012345678901234567890; let end = 42;\n```",
            24,
        );
        let shown = text(&lines);
        assert!(shown.contains("end") && shown.contains("42"), "{shown}");
    }

    #[test]
    fn editable_comment_highlighting_keeps_raw_syntax_separate_from_preview() {
        let body = "> **quoted** `code`";
        let raw = crate::ui::comment_panel::markdown_body_lines(&Theme::dark(), body, 80);
        assert_eq!(text(&raw), body);
        let preview = render(&Theme::dark(), body, 80);
        assert!(!text(&preview).contains("**"));
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    #[test]
    fn tables_preserve_cells_styles_alignment_and_width() {
        let theme = Theme::default();
        let source =
            "| Name | Result |\n| :--- | ---: |\n| **Alpha** | Passed |\n| Beta | Pending |";
        for width in [1, 8, 20, 80] {
            let lines = render(&theme, source, width);
            assert!(lines.iter().all(|l| l.width() <= width));
            let text = lines
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(!text.contains(":---"));
            if width >= 20 {
                assert!(text.contains("│ Alpha"));
                assert!(text.contains("Passed"));
                assert!(
                    lines
                        .iter()
                        .flat_map(|l| &l.spans)
                        .any(|s| s.content.contains("Alpha")
                            && s.style.add_modifier.contains(Modifier::BOLD))
                );
            }
        }
    }
}

use ratatui::{
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::theme::Theme;

#[derive(Clone, Copy)]
pub(crate) enum Tone {
    Primary,
    Muted,
    Accent,
    Success,
    Pending,
    Failure,
}

impl Tone {
    fn color(self, theme: &Theme) -> Color {
        match self {
            Self::Primary => theme.fg_primary,
            Self::Muted => theme.fg_secondary,
            Self::Accent => theme.border_focused,
            Self::Success => theme.diff_add,
            Self::Pending => theme.message_warning_fg,
            Self::Failure => theme.diff_del,
        }
    }
}

pub(crate) fn text(value: impl AsRef<str>, tone: Tone, theme: &Theme) -> Span<'static> {
    Span::styled(
        value
            .as_ref()
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>(),
        Style::default().fg(tone.color(theme)),
    )
}

pub(crate) fn section(title: &str, width: usize, theme: &Theme) -> Line<'static> {
    let title = text(title, Tone::Accent, theme).add_modifier(Modifier::BOLD);
    let rule = "─".repeat(width.saturating_sub(title.content.width() + 3));
    Line::from(vec![
        Span::raw(" "),
        title,
        Span::raw(" "),
        Span::styled(rule, Style::default().fg(theme.border_unfocused)),
    ])
}

pub(crate) fn field(
    label: &str,
    values: impl IntoIterator<Item = Span<'static>>,
    theme: &Theme,
) -> Line<'static> {
    let mut spans = vec![text(format!(" {label:<9} "), Tone::Muted, theme)];
    spans.extend(values);
    Line::from(spans)
}

pub(crate) fn badge(label: &str, tone: Tone, theme: &Theme) -> Span<'static> {
    let (marker, background) = match tone {
        Tone::Success => ("✓", theme.diff_add_bg),
        Tone::Pending => ("!", theme.message_warning_bg),
        Tone::Failure => ("×", theme.diff_del_bg),
        Tone::Accent => ("●", theme.bg_highlight),
        Tone::Primary | Tone::Muted => ("·", theme.bg_highlight),
    };
    let span = text(format!(" {marker} {label} "), tone, theme).bg(background);
    if matches!(tone, Tone::Failure) {
        span.add_modifier(Modifier::BOLD)
    } else {
        span
    }
}

pub(crate) fn chip(label: &str, theme: &Theme) -> Span<'static> {
    text(format!(" {label} "), Tone::Accent, theme).bg(theme.bg_highlight)
}

pub(crate) fn diff_stats(
    additions: u64,
    deletions: u64,
    theme: &Theme,
    base: Style,
) -> [Span<'static>; 3] {
    [
        Span::styled(format!("+{additions}"), base.fg(theme.diff_add)),
        Span::styled(" ", base),
        Span::styled(format!("-{deletions}"), base.fg(theme.diff_del)),
    ]
}

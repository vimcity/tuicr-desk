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
            Self::Pending => theme.pending,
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
    let mut span = text(format!(" {marker} {label} "), tone, theme).bg(background);
    if matches!(tone, Tone::Pending) {
        span.style.fg = Some(theme.message_warning_fg);
    }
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

fn midpoint(a: Color, b: Color) -> Color {
    match (a, b) {
        (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) => Color::Rgb(
            ((u16::from(ar) + u16::from(br)) / 2) as u8,
            ((u16::from(ag) + u16::from(bg)) / 2) as u8,
            ((u16::from(ab) + u16::from(bb)) / 2) as u8,
        ),
        _ => a,
    }
}

pub(crate) fn username_color(username: &str, theme: &Theme) -> Color {
    let palette = [
        theme.cursor_color,
        theme.mode_bg,
        midpoint(theme.comment_note, theme.branch_name),
        theme.file_renamed,
        theme.diff_add,
        theme.branch_name,
        midpoint(theme.file_renamed, theme.mode_bg),
    ];
    let mut hash = 2166136261u32;
    let normalized: String = username
        .trim()
        .trim_start_matches('@')
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    for byte in normalized.to_ascii_lowercase().bytes() {
        hash = (hash ^ u32::from(byte)).wrapping_mul(16777619);
    }
    palette[hash as usize % palette.len()]
}

pub(crate) fn username(name: &str, theme: &Theme) -> Span<'static> {
    let name = name.trim().trim_start_matches('@');
    let mut span = text(format!("@{name}"), Tone::Primary, theme);
    span.style.fg = Some(username_color(name, theme));
    span
}

pub(crate) fn user_badge(
    label: &str,
    author: &str,
    style: Style,
    theme: &Theme,
) -> Vec<Span<'static>> {
    if style.fg == Some(theme.fg_dim) {
        return vec![text(label, Tone::Muted, theme).style(style)];
    }
    let token = format!("@{author}");
    let safe = |text: &str| text.chars().filter(|c| !c.is_control()).collect::<String>();
    if let Some((before, after)) = label.split_once(&token) {
        vec![
            Span::styled(safe(before), style),
            Span::styled(safe(&token), style.fg(username_color(author, theme))),
            Span::styled(safe(after), style),
        ]
    } else {
        vec![Span::styled(safe(label), style)]
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    #[test]
    fn usernames_have_stable_normalized_theme_relative_colors() {
        for theme in [
            Theme::catppuccin_frappe(),
            Theme::catppuccin_latte(),
            Theme::dark(),
        ] {
            assert_eq!(
                username_color("alice", &theme),
                username_color(" @ALICE ", &theme)
            );
            assert_ne!(
                username_color("alice", &theme),
                username_color("bob", &theme)
            );
            assert_eq!(username("@alice", &theme).content, "@alice");
            assert!(!username("bob\x1b", &theme).content.contains('\x1b'));
        }
    }
    #[test]
    fn author_badges_keep_status_styles_and_apply_color_only_to_the_username() {
        let theme = Theme::catppuccin_frappe();
        let style = Style::default()
            .fg(theme.diff_add)
            .add_modifier(Modifier::BOLD);
        let spans = user_badge("[GitHub @alice approved]", "alice", style, &theme);
        assert_eq!(spans[0].style, style);
        assert_eq!(spans[2].style, style);
        assert_eq!(spans[1].style.fg, Some(username_color("alice", &theme)));
        assert_eq!(
            spans.iter().map(|s| s.content.as_ref()).collect::<String>(),
            "[GitHub @alice approved]"
        );
    }
}

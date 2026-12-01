use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::{Local, TimeZone, Utc};
use directories::BaseDirs;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph, Widget, Wrap};
use unicode_segmentation::UnicodeSegmentation;
use unicode_truncate::UnicodeTruncateStr;

use crate::index::SearchHit;
use crate::parse::{normalize_session_path, Agent, MessageRole, SessionMessage};
use crate::search_query::extract_highlight_terms;
use crate::tui::theme::Theme;

pub const STICKY_HEADER_HEIGHT: u16 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StickyHeader {
    pub from: String,
    pub datetime: String,
    pub subject: String,
}

impl StickyHeader {
    pub fn new(
        from: impl Into<String>,
        datetime: impl Into<String>,
        subject: impl Into<String>,
    ) -> Self {
        Self {
            from: from.into(),
            datetime: datetime.into(),
            subject: subject.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StickyLineMarker {
    pub line_index: usize,
    pub header: StickyHeader,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StickyRowMarker {
    pub row: usize,
    pub header: StickyHeader,
}

pub fn sticky_rows_from_line_markers(
    text: &Text<'_>,
    markers: &[StickyLineMarker],
    width: u16,
) -> Vec<StickyRowMarker> {
    if markers.is_empty() || width == 0 {
        return Vec::new();
    }

    let mut markers = markers.to_vec();
    markers.sort_by_key(|marker| marker.line_index);
    let mut rows = Vec::with_capacity(markers.len());
    let mut marker_index = 0usize;
    let mut row = 0usize;

    for (line_index, line) in text.lines.iter().enumerate() {
        while marker_index < markers.len() && markers[marker_index].line_index == line_index {
            rows.push(StickyRowMarker {
                row,
                header: markers[marker_index].header.clone(),
            });
            marker_index += 1;
        }
        row += wrapped_text_height(&Text::from(line.clone()), width).max(1);
    }

    while marker_index < markers.len() {
        rows.push(StickyRowMarker {
            row,
            header: markers[marker_index].header.clone(),
        });
        marker_index += 1;
    }

    rows
}

pub fn sticky_header_for_scroll(
    markers: &[StickyRowMarker],
    scroll: usize,
) -> Option<StickyHeader> {
    markers
        .iter()
        .rev()
        .find(|marker| marker.row <= scroll)
        .or_else(|| markers.first())
        .map(|marker| marker.header.clone())
}

pub fn agent_badge(agent: Agent, theme: &Theme) -> (&'static str, Color) {
    match agent {
        Agent::Claude => ("C", theme.claude),
        Agent::Codex => ("X", theme.codex),
        Agent::Antigravity => ("A", theme.antigravity),
    }
}

pub fn parse_highlighted_html(html: &str, base: Style, highlight: Style) -> Line<'static> {
    let mut spans = Vec::new();
    let mut remaining = html;
    let mut current = base;

    while !remaining.is_empty() {
        if let Some(rest) = remaining.strip_prefix("<b>") {
            current = base.patch(highlight);
            remaining = rest;
            continue;
        }

        if let Some(rest) = remaining.strip_prefix("</b>") {
            current = base;
            remaining = rest;
            continue;
        }

        let next_tag = remaining.find('<').unwrap_or(remaining.len());
        if next_tag == 0 {
            let mut chars = remaining.chars();
            if let Some(ch) = chars.next() {
                spans.push(Span::styled(ch.to_string(), current));
                remaining = chars.as_str();
                continue;
            }
        } else {
            let chunk = &remaining[..next_tag];
            spans.push(Span::styled(unescape_html(chunk), current));
            remaining = &remaining[next_tag..];
        }
    }

    Line::from(spans)
}

pub fn list_title(hit: &SearchHit) -> String {
    let title = abbreviate_home_path(&session_display_title(
        hit.session.agent,
        &hit.session.project,
    ));
    if hit.session.trashed {
        format!("trashed · {title}")
    } else {
        title
    }
}

pub fn session_display_title(agent: Agent, project: &str) -> String {
    match agent {
        Agent::Claude => project.to_owned(),
        Agent::Codex => project.to_owned(),
        Agent::Antigravity => project.to_owned(),
    }
}

pub fn block_title<'a>(title: impl Into<Line<'a>>) -> Line<'a> {
    let mut title = title.into();
    title.spans.insert(0, Span::raw("─"));
    title
}

pub fn right_block_title<'a>(title: impl Into<Line<'a>>) -> Line<'a> {
    let mut title = title.into();
    title.spans.push(Span::raw("─"));
    title.right_aligned()
}

pub fn list_meta(hit: &SearchHit) -> String {
    let mut meta = format!(
        "{} lines · {}",
        format_line_count(hit.session.lines),
        relative_time(hit.session.modified_ts)
    );
    if hit.is_live {
        meta.push_str(" · live");
    }
    meta
}

pub fn format_line_count(lines: usize) -> String {
    let digits = lines.to_string();
    let grouped = digits
        .chars()
        .rev()
        .enumerate()
        .flat_map(|(index, ch)| {
            let mut chunk = Vec::new();
            if index > 0 && index % 3 == 0 {
                chunk.push(',');
            }
            chunk.push(ch);
            chunk
        })
        .collect::<Vec<_>>();
    let grouped = grouped.into_iter().rev().collect::<String>();
    format!("{grouped} lines")
}

pub fn relative_time(modified_ts: u64) -> String {
    let now = Utc::now().timestamp().max(0) as u64;
    let age = now.saturating_sub(modified_ts);
    match age {
        0..=59 => format!("{age}s"),
        60..=3_599 => format!("{}m", age / 60),
        3_600..=86_399 => format!("{}h", age / 3_600),
        86_400..=2_592_000 => format!("{}d", age / 86_400),
        _ => format_local_date(modified_ts),
    }
}

pub fn card_relative_time(modified_ts: u64, now: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    const WEEK: u64 = 7 * DAY;

    let age = now.abs_diff(modified_ts);
    let mut label = match age {
        age if age < MINUTE => format!("{age}s"),
        age if age < 30 * MINUTE => format_age_parts(age / MINUTE, 'm', age % MINUTE, 's'),
        age if age < HOUR => format!("{}m", age / MINUTE),
        age if age < 12 * HOUR => format_age_parts(age / HOUR, 'h', age % HOUR / MINUTE, 'm'),
        age if age < DAY => format!("{}h", age / HOUR),
        age if age < WEEK => format_age_parts(age / DAY, 'd', age % DAY / HOUR, 'h'),
        age if age < 8 * WEEK => format_age_parts(age / WEEK, 'w', age % WEEK / DAY, 'd'),
        _ => format_local_date(modified_ts),
    };
    if modified_ts > now {
        label.push_str(" (future)");
    }
    label
}

fn format_age_parts(major: u64, major_unit: char, minor: u64, minor_unit: char) -> String {
    if minor == 0 {
        format!("{major}{major_unit}")
    } else {
        format!("{major}{major_unit} {minor}{minor_unit}")
    }
}

fn format_local_date(timestamp: u64) -> String {
    i64::try_from(timestamp)
        .ok()
        .and_then(|timestamp| Local.timestamp_opt(timestamp, 0).single())
        .map(|time| time.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| timestamp.to_string())
}

pub fn role_label(role: MessageRole) -> &'static str {
    match role {
        MessageRole::User => "User",
        MessageRole::Assistant => "Assistant",
        MessageRole::System => "System",
        MessageRole::Summary => "Summary",
        MessageRole::ToolCall => "Tool",
        MessageRole::ToolResult => "Result",
    }
}

pub fn session_message_label(message: &SessionMessage) -> String {
    match (&message.role, &message.tool_name) {
        (MessageRole::ToolCall, Some(name)) => format!("\u{203a} {name}"),
        (MessageRole::ToolResult, Some(name)) => format!("\u{2039} {name}"),
        (MessageRole::ToolCall, None) => "\u{203a} tool".to_owned(),
        (MessageRole::ToolResult, None) => "\u{2039} result".to_owned(),
        _ => role_label(message.role).to_owned(),
    }
}

pub fn highlight_spans(
    text: &str,
    query: &str,
    base: Style,
    highlight: Style,
) -> Vec<Span<'static>> {
    let terms = extract_highlight_terms(query);
    highlight_spans_with_terms(text, &terms, base, highlight)
}

pub fn highlight_spans_with_terms(
    text: &str,
    terms: &[String],
    base: Style,
    highlight: Style,
) -> Vec<Span<'static>> {
    if terms.is_empty() {
        return vec![Span::styled(text.to_owned(), base)];
    }

    let lower = text.to_ascii_lowercase();
    let mut spans = Vec::new();
    let mut index = 0usize;
    while index < text.len() {
        let mut matched_len = 0usize;
        for term in terms {
            if lower[index..].starts_with(term) {
                matched_len = matched_len.max(term.len());
            }
        }

        if matched_len > 0 {
            spans.push(Span::styled(
                text[index..index + matched_len].to_owned(),
                highlight,
            ));
            index += matched_len;
            continue;
        }

        let next = text[index..]
            .grapheme_indices(true)
            .nth(1)
            .map(|(offset, _)| index + offset)
            .unwrap_or(text.len());
        spans.push(Span::styled(text[index..next].to_owned(), base));
        index = next;
    }

    spans
}

pub fn highlight_styled_spans(
    spans: Vec<Span<'static>>,
    terms: &[String],
    overlay: Style,
) -> Vec<Span<'static>> {
    if terms.is_empty() {
        return spans;
    }

    let mut highlighted = Vec::new();
    for span in spans {
        let style = span.style;
        highlighted.extend(highlight_spans_with_terms(
            span.content.as_ref(),
            terms,
            style,
            style.patch(overlay),
        ));
    }

    highlighted
}

pub fn truncate_plain(value: &str, width: usize) -> String {
    let filtered = value
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>();
    let (truncated, _) = filtered.unicode_truncate(width);
    truncated.to_owned()
}

pub fn truncate_with_ellipsis(value: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if Span::raw(value).width() <= width {
        return truncate_plain(value, width);
    }
    if width == 1 {
        return "…".to_owned();
    }
    let mut budget = width.saturating_sub(1);
    let mut truncated = truncate_plain(value, budget);
    while Span::raw(&truncated).width() + Span::raw("…").width() > width && !truncated.is_empty()
    {
        budget = budget.saturating_sub(1);
        truncated = truncate_plain(value, budget);
    }
    format!("{truncated}…")
}

pub fn bottom_border_session_id<'a>(
    session_id: &str,
    width: u16,
    theme: &Theme,
) -> Option<Line<'a>> {
    let slot_width = width.saturating_sub(2) as usize;
    if slot_width == 0 || session_id.trim().is_empty() {
        return None;
    }
    let display_id = truncate_with_ellipsis(session_id.trim(), slot_width);
    if display_id.is_empty() {
        return None;
    }
    Some(Line::from(Span::styled(display_id, Style::default().fg(theme.muted))).centered())
}

pub fn top_border_session_name(
    session_name: &str,
    width: u16,
    left_title_width: usize,
    right_title_width: usize,
    theme: &Theme,
) -> Option<Line<'static>> {
    // Reserve equal space at both ends to keep the name centered on the panel,
    // with one border cell separating it from either existing title.
    let side_width = left_title_width.max(right_title_width).saturating_add(1);
    let slot_width = usize::from(width)
        .saturating_sub(2)
        .saturating_sub(side_width.saturating_mul(2));
    let name = session_name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if slot_width == 0 || name.is_empty() {
        return None;
    }
    let display_name = truncate_with_ellipsis(&name, slot_width);
    if display_name.is_empty() {
        return None;
    }
    Some(Line::from(Span::styled(display_name, Style::default().fg(theme.text))).centered())
}

pub fn wrapped_text_height(text: &Text<'_>, width: u16) -> usize {
    use ratatui::widgets::{Paragraph, Wrap};
    Paragraph::new(text.clone())
        .wrap(Wrap { trim: false })
        .line_count(width)
}

pub struct FullLineBackgroundParagraph<'a> {
    text: Text<'a>,
    block: Option<Block<'a>>,
    scroll: usize,
    prewrapped: bool,
}

impl<'a> FullLineBackgroundParagraph<'a> {
    pub fn new(text: Text<'a>) -> Self {
        Self {
            text,
            block: None,
            scroll: 0,
            prewrapped: false,
        }
    }

    /// Draw rows already produced by the shared layout transform.
    pub fn prewrapped(text: Text<'a>) -> Self {
        Self {
            prewrapped: true,
            ..Self::new(text)
        }
    }

    pub fn block(mut self, block: Block<'a>) -> Self {
        self.block = Some(block);
        self
    }

    pub fn scroll(mut self, scroll: usize) -> Self {
        self.scroll = scroll;
        self
    }
}

impl Widget for FullLineBackgroundParagraph<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let inner = self.block.as_ref().map_or(area, |block| block.inner(area));
        if self.prewrapped {
            let mut visible = self.text;
            visible.lines = visible
                .lines
                .into_iter()
                .skip(self.scroll)
                .take(usize::from(inner.height))
                .collect();
            if let Some(block) = self.block {
                block.render(area, buf);
            }
            super::text_layout::render_prepared(&visible, inner, buf, 0);
            for (row, line) in visible.lines.iter().enumerate() {
                if let Some(bg) = line.style.bg.filter(|bg| *bg != Color::Reset) {
                    fill_reset_background_cells(inner, row as u16, bg, buf);
                }
            }
            return;
        }
        let paragraph = Paragraph::new(self.text.clone())
            .wrap(Wrap { trim: false })
            .scroll((self.scroll.min(u16::MAX as usize) as u16, 0));
        let paragraph = if let Some(block) = self.block {
            paragraph.block(block)
        } else {
            paragraph
        };

        paragraph.render(area, buf);
        fill_line_background_tails(&self.text, inner, self.scroll, buf);
    }
}

fn fill_line_background_tails(text: &Text<'_>, area: Rect, scroll: usize, buf: &mut Buffer) {
    if area.is_empty() {
        return;
    }

    let mut rendered_row = 0usize;
    for line in &text.lines {
        let line_height = wrapped_text_height(&Text::from(line.clone()), area.width).max(1);
        for _ in 0..line_height {
            if rendered_row >= scroll {
                let viewport_row = rendered_row - scroll;
                if viewport_row >= area.height as usize {
                    return;
                }
                if let Some(bg) = line.style.bg.filter(|bg| *bg != Color::Reset) {
                    fill_reset_background_cells(area, viewport_row as u16, bg, buf);
                }
            }
            rendered_row += 1;
        }
    }
}

fn fill_reset_background_cells(area: Rect, viewport_row: u16, bg: Color, buf: &mut Buffer) {
    let y = area.y.saturating_add(viewport_row);
    for x in area.x..area.right() {
        let cell = &mut buf[(x, y)];
        if cell.bg == Color::Reset {
            cell.set_bg(bg);
        }
    }
}

pub struct StickyHeaderWidget<'a> {
    header: Option<&'a StickyHeader>,
    theme: &'a Theme,
}

impl<'a> StickyHeaderWidget<'a> {
    pub fn new(header: Option<&'a StickyHeader>, theme: &'a Theme) -> Self {
        Self { header, theme }
    }
}

impl Widget for StickyHeaderWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }

        let empty = StickyHeader::new("", "", "");
        let header = self.header.unwrap_or(&empty);
        let from_value = if header.datetime.is_empty() {
            header.from.clone()
        } else if header.from.is_empty() {
            header.datetime.clone()
        } else {
            format!("{} - {}", header.from, header.datetime)
        };
        let from = sticky_header_line("From   : ", &from_value, area.width, self.theme);
        let subject = sticky_header_line("Subject: ", &header.subject, area.width, self.theme);
        let rule = Line::from(Span::styled(
            "─".repeat(area.width as usize),
            Style::default().fg(self.theme.border),
        ));

        Paragraph::new(from).render(Rect::new(area.x, area.y, area.width, 1), buf);
        if area.height > 1 {
            Paragraph::new(subject).render(Rect::new(area.x, area.y + 1, area.width, 1), buf);
        }
        if area.height > 2 {
            Paragraph::new(rule).render(Rect::new(area.x, area.y + 2, area.width, 1), buf);
        }
    }
}

fn sticky_header_line(
    label: &'static str,
    value: &str,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let label_width = label.len();
    let value_width = width as usize;
    let value_width = value_width.saturating_sub(label_width);
    Line::from(vec![
        Span::styled(
            label,
            Style::default()
                .fg(theme.muted)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            truncate_plain(value, value_width),
            Style::default().fg(theme.text),
        ),
    ])
}

fn unescape_html(value: &str) -> String {
    value
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

pub fn abbreviate_home_path(value: &str) -> String {
    static HOME_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    abbreviate_home_path_with(value, HOME_DIR.get_or_init(discover_home_dir).as_deref())
}

fn abbreviate_home_path_with(value: &str, home_dir: Option<&Path>) -> String {
    let Some(home_dir) = home_dir else {
        return value.to_owned();
    };
    let normalized_value = normalize_session_path(value);
    let normalized_home = normalize_session_path(&home_dir.to_string_lossy());
    let Ok(relative) = Path::new(normalized_value.as_str()).strip_prefix(&normalized_home) else {
        return value.to_owned();
    };

    if relative.as_os_str().is_empty() {
        return "~".to_owned();
    }

    Path::new("~").join(relative).display().to_string()
}

fn discover_home_dir() -> Option<PathBuf> {
    BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use chrono::{Local, TimeZone};
    use ratatui::backend::TestBackend;
    use ratatui::style::{Color, Style};
    use ratatui::text::{Line, Span};
    use ratatui::widgets::{Block, Borders};
    use ratatui::Terminal;
    use unicode_segmentation::UnicodeSegmentation;

    use ratatui::text::Text;

    use super::{
        abbreviate_home_path_with, block_title, bottom_border_session_id, card_relative_time,
        highlight_spans, highlight_styled_spans, list_title, parse_highlighted_html,
        right_block_title, session_display_title, sticky_header_for_scroll,
        sticky_rows_from_line_markers, top_border_session_name, truncate_plain,
        truncate_with_ellipsis, wrapped_text_height, FullLineBackgroundParagraph, StickyHeader,
        StickyLineMarker,
    };
    use crate::index::{SearchHit, StoredSession};
    use crate::parse::{Agent, DerivationType};
    use crate::tui::theme::Theme;

    #[test]
    fn card_relative_time_respects_cutoffs_and_truncates_units() {
        let modified_ts = Local
            .with_ymd_and_hms(2026, 10, 1, 12, 0, 0)
            .single()
            .unwrap()
            .timestamp() as u64;
        for (age, expected) in [
            (0, "0s"),
            (59, "59s"),
            (60, "1m"),
            (301, "5m 1s"),
            (1_799, "29m 59s"),
            (1_800, "30m"),
            (3_599, "59m"),
            (3_600, "1h"),
            (43_199, "11h 59m"),
            (43_200, "12h"),
            (86_399, "23h"),
            (86_400, "1d"),
            (604_799, "6d 23h"),
            (604_800, "1w"),
            (4_838_399, "7w 6d"),
            (4_838_400, "2026-10-01"),
        ] {
            assert_eq!(card_relative_time(modified_ts, modified_ts + age), expected);
        }

        assert_eq!(
            card_relative_time(modified_ts, modified_ts - 301),
            "5m 1s (future)"
        );
        assert_eq!(
            card_relative_time(modified_ts, modified_ts - 4_838_400),
            "2026-10-01 (future)"
        );
    }

    #[test]
    fn highlight_parser_handles_literal_angle_brackets() {
        let line = parse_highlighted_html(
            "<environment_context> plain <b>match</b>",
            Style::default(),
            Style::default(),
        );

        let rendered = line
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();

        assert_eq!(rendered, "<environment_context> plain match");
    }

    #[test]
    fn truncate_plain_stays_on_grapheme_boundaries() {
        let value = "Plan 👨‍👩‍👧‍👦 sprint";
        let truncated = truncate_plain(value, 7);
        let graphemes = UnicodeSegmentation::graphemes(value, true).collect::<Vec<_>>();

        assert!((0..=graphemes.len()).any(|count| graphemes[..count].concat() == truncated));
    }

    #[test]
    fn highlight_spans_preserve_complex_unicode_text() {
        let spans = highlight_spans(
            "Ship 👨‍👩‍👧‍👦 plan 漢字",
            "plan",
            Style::default(),
            Style::default(),
        );
        let rendered = spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();

        assert_eq!(rendered, "Ship 👨‍👩‍👧‍👦 plan 漢字");
    }

    #[test]
    fn highlighted_html_preserves_base_foreground_when_overlay_only_sets_background() {
        let base = Style::default().fg(Color::Green);
        let overlay = Style::default().bg(Color::Blue);
        let line = parse_highlighted_html("plain <b>match</b>", base, overlay);

        assert_eq!(line.spans[1].content.as_ref(), "match");
        assert_eq!(line.spans[1].style.fg, Some(Color::Green));
        assert_eq!(line.spans[1].style.bg, Some(Color::Blue));
    }

    #[test]
    fn highlight_styled_spans_preserves_existing_modifiers() {
        let spans = highlight_styled_spans(
            vec![ratatui::text::Span::styled(
                "alpha beta",
                Style::default().add_modifier(ratatui::style::Modifier::ITALIC),
            )],
            &[String::from("alpha")],
            Style::default().add_modifier(ratatui::style::Modifier::BOLD),
        );

        assert_eq!(spans[0].content.as_ref(), "alpha");
        assert!(spans[0]
            .style
            .add_modifier
            .contains(ratatui::style::Modifier::ITALIC));
        assert!(spans[0]
            .style
            .add_modifier
            .contains(ratatui::style::Modifier::BOLD));
    }

    #[test]
    fn wrapped_text_height_counts_wide_wrapped_lines() {
        let text = Text::from("alpha\n漢字漢字\n");
        assert_eq!(wrapped_text_height(&text, 4), 4);
    }

    #[test]
    fn full_line_background_paragraph_extends_line_bg_to_inner_edge() {
        let bg = Color::Blue;
        let mut line = Line::from(Span::styled("hi", Style::default().fg(Color::White).bg(bg)));
        line.style = Style::default().bg(bg);
        let text = Text::from(line);
        let backend = TestBackend::new(10, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                frame.render_widget(
                    FullLineBackgroundParagraph::new(text.clone())
                        .block(Block::default().borders(Borders::ALL)),
                    frame.area(),
                );
            })
            .unwrap();

        let rendered = terminal.backend().buffer();
        assert_eq!(rendered[(8, 1)].symbol(), " ");
        assert_eq!(rendered[(8, 1)].bg, bg);
        assert_ne!(rendered[(9, 1)].bg, bg);
    }

    #[test]
    fn full_line_background_paragraph_preserves_search_match_bg() {
        let line_bg = Color::Blue;
        let match_bg = Color::Yellow;
        let mut line = Line::from(vec![
            Span::styled("alpha", Style::default().bg(match_bg)),
            Span::styled(" beta", Style::default().bg(line_bg)),
        ]);
        line.style = Style::default().bg(line_bg);
        let text = Text::from(line);
        let backend = TestBackend::new(14, 1);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                frame.render_widget(FullLineBackgroundParagraph::new(text.clone()), frame.area());
            })
            .unwrap();

        let rendered = terminal.backend().buffer();
        assert_eq!(rendered[(0, 0)].bg, match_bg);
        assert_eq!(rendered[(4, 0)].bg, match_bg);
        assert_eq!(rendered[(5, 0)].bg, line_bg);
        assert_eq!(rendered[(13, 0)].bg, line_bg);
    }

    #[test]
    fn full_line_background_paragraph_extends_wrapped_and_scrolled_rows() {
        let bg = Color::Green;
        let mut line = Line::from(Span::styled(
            "alpha beta gamma",
            Style::default().fg(Color::White).bg(bg),
        ));
        line.style = Style::default().bg(bg);
        let text = Text::from(line);
        let backend = TestBackend::new(8, 2);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                frame.render_widget(
                    FullLineBackgroundParagraph::new(text.clone()).scroll(1),
                    frame.area(),
                );
            })
            .unwrap();

        let rendered = terminal.backend().buffer();
        assert_eq!(rendered[(7, 0)].bg, bg);
        assert_eq!(rendered[(7, 1)].bg, bg);
    }

    #[test]
    fn sticky_rows_follow_wrapped_line_positions() {
        let text = Text::from(vec![Line::from("alpha beta gamma"), Line::from("delta")]);
        let markers = vec![
            StickyLineMarker {
                line_index: 0,
                header: StickyHeader::new("User", "", ""),
            },
            StickyLineMarker {
                line_index: 1,
                header: StickyHeader::new("Agent", "", "Reply"),
            },
        ];

        let rows = sticky_rows_from_line_markers(&text, &markers, 8);

        assert_eq!(rows[0].row, 0);
        assert_eq!(rows[1].row, 3);
        assert_eq!(
            sticky_header_for_scroll(&rows, 2).map(|header| header.from),
            Some("User".to_owned())
        );
        assert_eq!(
            sticky_header_for_scroll(&rows, 3).map(|header| header.from),
            Some("Agent".to_owned())
        );
    }

    #[test]
    fn abbreviates_paths_under_home_dir() {
        let home = std::env::temp_dir().join("example-home");
        let path = home.join("my").join("aics");
        let abbreviated = abbreviate_home_path_with(&path.to_string_lossy(), Some(&home));

        assert_eq!(
            abbreviated,
            ["~", "my", "aics"].join(std::path::MAIN_SEPARATOR_STR)
        );
    }

    #[test]
    fn leaves_non_home_paths_unchanged() {
        let unchanged = abbreviate_home_path_with(
            "/worktrees/aics",
            Some(Path::new("/data/data/com.termux/files/home/p")),
        );

        assert_eq!(unchanged, "/worktrees/aics");
    }

    #[test]
    #[cfg(unix)]
    fn abbreviates_termux_package_alias_paths_under_home_dir() {
        let abbreviated = abbreviate_home_path_with(
            "/data/data/com/termux/files/home/p/my/aics",
            Some(Path::new("/data/data/com.termux/files/home/p")),
        );

        assert_eq!(abbreviated, "~/my/aics");
    }

    #[test]
    fn claude_display_title_ignores_custom_slug() {
        let title =
            session_display_title(crate::parse::Agent::Claude, "/Users/testuser/projects/aics");

        assert_eq!(title, "/Users/testuser/projects/aics");
    }

    #[test]
    fn codex_display_title_uses_project_even_when_custom_title_is_present() {
        let title =
            session_display_title(crate::parse::Agent::Codex, "/Users/testuser/projects/aics");

        assert_eq!(title, "/Users/testuser/projects/aics");
    }

    #[test]
    fn list_title_prefixes_trashed_sessions() {
        let mut hit = SearchHit {
            session: StoredSession {
                session_id: "session-123".to_owned(),
                agent: Agent::Claude,
                project: "/tmp/demo".to_owned(),
                branch: None,
                cwd: Some("/tmp/demo".to_owned()),
                modified_ts: 0,
                lines: 1,
                file_path: PathBuf::from("/tmp/demo/session.jsonl"),
                first_msg_role: None,
                first_msg_content: String::new(),
                last_msg_role: None,
                last_msg_content: String::new(),
                first_user_msg_content: String::new(),
                derivation_type: DerivationType::Original,
                is_sidechain: false,
                custom_title: None,
                session_info: None,
                trashed: false,
                original_path: None,
                superseded_by: None,
                history: None,
                source: None,
            },
            snippet_html: String::new(),
            score: 0.0,
            is_live: false,
        };

        assert_eq!(list_title(&hit), "/tmp/demo");
        hit.session.trashed = true;
        assert_eq!(list_title(&hit), "trashed · /tmp/demo");
    }

    #[test]
    fn block_title_prefixes_top_border_dash() {
        let title = block_title(Line::from("Viewer · 9%"));
        let rendered = title
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();

        assert_eq!(rendered, "─Viewer · 9%");
    }

    #[test]
    fn right_block_title_suffixes_top_border_dash() {
        let title = right_block_title(Line::from("^L help"));
        let rendered = title
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();

        assert_eq!(rendered, "^L help─");
        assert_eq!(title.alignment, Some(ratatui::layout::Alignment::Right));
    }

    #[test]
    fn right_block_title_renders_dash_before_corner() {
        let backend = TestBackend::new(16, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                let block = Block::default()
                    .borders(Borders::ALL)
                    .title(right_block_title("^L help"));
                frame.render_widget(block, frame.area());
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        let top_border = (0..buffer.area.width)
            .map(|x| buffer[(x, 0)].symbol())
            .collect::<String>();

        assert_eq!(top_border, "┌──────^L help─┐");
    }

    #[test]
    fn bottom_border_session_id_centers_and_truncates() {
        let theme = Theme::default();
        let session_id = "01a0de86-f044-7590-8583-142af6a3e0b2";

        // Full display without truncation when width allows (slot = 66)
        let backend = TestBackend::new(68, 3);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let mut block = Block::default()
                    .borders(Borders::ALL)
                    .border_type(ratatui::widgets::BorderType::Rounded);
                if let Some(title) =
                    bottom_border_session_id(session_id, frame.area().width, &theme)
                {
                    block = block.title_bottom(title);
                }
                frame.render_widget(block, frame.area());
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        let bottom_border = (0..buffer.area.width)
            .map(|x| buffer[(x, 2)].symbol())
            .collect::<String>();
        assert_eq!(
            bottom_border,
            "╰───────────────01a0de86-f044-7590-8583-142af6a3e0b2───────────────╯"
        );

        // Truncated with ellipsis when slot width is smaller than ID (slot = 18)
        let backend = TestBackend::new(20, 3);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let mut block = Block::default()
                    .borders(Borders::ALL)
                    .border_type(ratatui::widgets::BorderType::Rounded);
                if let Some(title) =
                    bottom_border_session_id(session_id, frame.area().width, &theme)
                {
                    block = block.title_bottom(title);
                }
                frame.render_widget(block, frame.area());
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        let bottom_border = (0..buffer.area.width)
            .map(|x| buffer[(x, 2)].symbol())
            .collect::<String>();
        assert_eq!(bottom_border, "╰01a0de86-f044-759…╯");

        // Returns None when width is too small or session_id is empty
        assert!(bottom_border_session_id(session_id, 2, &theme).is_none());
        assert!(bottom_border_session_id(session_id, 1, &theme).is_none());
        assert!(bottom_border_session_id("", 68, &theme).is_none());
        assert!(bottom_border_session_id("   ", 68, &theme).is_none());
    }

    #[test]
    fn top_border_session_name_centers_without_overlapping_controls() {
        let theme = Theme::default();
        let left = block_title("Preview (^V)");
        let right = right_block_title("PgUp/PgDn");

        for (width, name, expected) in [
            (68, "Named task", "Named task"),
            (40, "a long session name", "a long se…"),
            (40, "名前名前名前名前", "名前名前…"),
            (68, "  Named\n\ttask  ", "Named task"),
        ] {
            let title = top_border_session_name(name, width, left.width(), right.width(), &theme)
                .expect("room for session name");
            assert_eq!(title.to_string(), expected);
            let title_width = title.width() as u16;
            let mut terminal = Terminal::new(TestBackend::new(width, 3)).unwrap();
            terminal
                .draw(|frame| {
                    let block = Block::default()
                        .borders(Borders::ALL)
                        .title(left.clone())
                        .title(right.clone())
                        .title_top(title.clone());
                    frame.render_widget(block, frame.area());
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let border = (0..width)
                .map(|x| buffer[(x, 0)].symbol())
                .collect::<String>();
            assert!(border.contains("Preview (^V)"), "{border}");
            assert!(border.contains("PgUp/PgDn"), "{border}");
            let start = (width - title_width) / 2;
            assert_eq!(buffer[(start - 1, 0)].symbol(), "─");
            assert_eq!(buffer[(start + title_width, 0)].symbol(), "─");
            let mut x = start;
            for grapheme in expected.graphemes(true) {
                assert_eq!(buffer[(x, 0)].symbol(), grapheme);
                x += Span::raw(grapheme).width() as u16;
            }
        }

        for width in 0..=30 {
            assert!(top_border_session_name(
                "Named task",
                width,
                left.width(),
                right.width(),
                &theme
            )
            .is_none());
        }
        assert!(
            top_border_session_name(" \n\t ", 68, left.width(), right.width(), &theme).is_none()
        );
    }

    #[test]
    fn truncate_with_ellipsis_various_widths() {
        assert_eq!(truncate_with_ellipsis("hello world", 0), "");
        assert_eq!(truncate_with_ellipsis("hello world", 1), "…");
        assert_eq!(truncate_with_ellipsis("hello world", 5), "hell…");
        assert_eq!(truncate_with_ellipsis("hello world", 11), "hello world");
        assert_eq!(truncate_with_ellipsis("hello world", 15), "hello world");
    }
}

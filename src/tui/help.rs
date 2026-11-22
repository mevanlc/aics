use std::fmt;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;
use ratatui_textarea::TextArea;

use crate::ring_cursor::RingCursor;
use crate::tui::keymap_hint::{self, KeymapHint};
use crate::tui::layout;
use crate::tui::markdown::render_help_markdown;
use crate::tui::theme::Theme;
use crate::tui::util::block_title;

const HELP_HINTS: [KeymapHint; 4] = [
    KeymapHint::new("Esc", "clear/close"),
    KeymapHint::new("Tab", "switch tab"),
    KeymapHint::new("↑↓", "move"),
    KeymapHint::new("Type", "filter"),
];
const DETAIL_HINTS: [KeymapHint; 2] = [
    KeymapHint::new("⇧↑↓", "scroll"),
    KeymapHint::new("⇧PgUp/PgDn", "page"),
];
const HELP_TABS: [HelpTab; 2] = [HelpTab::SessionList, HelpTab::Viewer];

const PAGE_STEP: i16 = 8;
const MOUSE_SCROLL_STEP: i16 = 3;
const LEFT_PANEL_PREFERRED_WIDTH: u16 = 36;
const RIGHT_PANEL_MIN_CONTENT_WIDTH: u16 = 12;
const RIGHT_PANEL_HORIZONTAL_CHROME: u16 = 3;
const RIGHT_PANEL_MIN_WIDTH: u16 = RIGHT_PANEL_MIN_CONTENT_WIDTH + RIGHT_PANEL_HORIZONTAL_CHROME;
const HELP_KEY_COLUMN_WIDTH: usize = 12;

const SEARCH_HELP: &str = include_str!("help/search.md");

const SESSION_LIST_ITEMS: [HelpItem; 23] = [
    HelpItem::new("Search", "filter sessions", SEARCH_HELP),
    HelpItem::new(
        "^L",
        "open this help",
        "Open help on the **Session List** tab. Type in the help filter to find a shortcut, or press `Tab` to switch to the **Viewer** tab.",
    ),
    HelpItem::new(
        "Esc",
        "clear query / quit",
        "Press `Esc` to clear the query and refresh the results. With an empty query, `Esc` exits AICS.",
    ),
    HelpItem::new(
        "↑↓",
        "select session",
        "Move the highlighted session up or down in the result list without opening the actions menu.",
    ),
    HelpItem::new(
        "PgUp / PgDn",
        "page preview or list",
        "`PgUp` and `PgDn` scroll the preview by one page. When the preview is hidden, they page through the session list.",
    ),
    HelpItem::new(
        "Home / End",
        "jump to top / bottom",
        "`Home` and `End` jump to the top and bottom of the preview. When the preview is hidden, they jump to the first and last sessions in the list.",
    ),
    HelpItem::new(
        "Enter",
        "open actions",
        "Open the actions menu for the selected session to view, export, copy metadata, trash, resume, or fork it. Export can include the complete session or just the content shown by the `Ctrl+F` display options.",
    ),
    HelpItem::new(
        "^T / Enter d",
        "trash session",
        "Move the selected session to AICS trash with `Ctrl+T` or `Enter` followed by `d`. Trashing a session that's already in the trash permanently deletes it.\n\nIn rules preview, `Ctrl+T` opens confirmation for the marked proposals.",
    ),
    HelpItem::new(
        "^F",
        "filters",
        "Change which sessions are searched and which parts of the conversation appear in the preview and viewer.\n\n- `Enter` applies your changes.\n- `Ctrl+S` applies and saves them as startup defaults.",
    ),
    HelpItem::new(
        "^G",
        "toggle scope",
        "Switch between **Global** and the **current working directory** and rerun the current search.",
    ),
    HelpItem::new(
        "^S",
        "settings",
        "Open settings to change theme, CLI handoff commands, session separators, snippet line count, and search history count (0 disables history).",
    ),
    HelpItem::new(
        "^R",
        "search history",
        "Save the current query and use it to filter your search history.\n\n- `↑` / `↓` or `Ctrl+P` / `Ctrl+N` selects a saved search.\n- `Enter` recalls it.\n- `Esc` returns to the current search.\n\nAICS keeps up to 100 unique queries by default and saves them automatically after a one-second pause. Configure `history_save_count` and `history_save_dwell_ms` in `settings.json`. Set the count to `0` to disable history.",
    ),
    HelpItem::new(
        "^V",
        "preview",
        "Show or hide the preview pane. This preference is saved so the next launch uses the same preview visibility.",
    ),
    HelpItem::new(
        "^N / ^P",
        "preview matches",
        "When the preview pane is visible and the search query is non-empty, jump to the first/next or previous/last highlighted match inside the preview, including matches outside the visible viewport.",
    ),
    HelpItem::new(
        "Shift ↑ / ↓",
        "jump message/event",
        "When the preview pane is visible, jump to the previous or next message or event boundary in the preview.",
    ),
    HelpItem::new(
        "^Shift ↑ / ↓",
        "jump user message",
        "When the preview pane is visible, jump backward or forward to the previous or next user-authored message, skipping assistant replies, tool calls, and tool results.",
    ),
    HelpItem::new(
        "^O",
        "two-line topbar",
        "Toggle two-line session card topbars. The second row shows the session title and recorded Git branch, leaving the snippet for session text or summaries. This preference is saved for the next launch.",
    ),
    HelpItem::new(
        "^Y",
        "cycle snippet",
        "Cycle the selected session card snippet between session text and available summaries. The preview pane always shows all available summaries plus the session log.",
    ),
    HelpItem::new(
        "Shift ← / →",
        "resize preview",
        "Move the preview divider with `Shift+←` and `Shift+→`.",
    ),
    HelpItem::new(
        "^C",
        "quit immediately",
        "Exit the TUI without changing the current query or selection state first.",
    ),
    HelpItem::new(
        "Double click",
        "view session",
        "Double-click a session card in the result list to open the full-session viewer directly.",
    ),
    HelpItem::new(
        "Mouse scroll",
        "scroll sessions",
        "Scroll over the session list to move the selection up or down without opening the actions menu.",
    ),
    HelpItem::new(
        "Mouse scroll",
        "scroll preview",
        "Scroll over the preview pane to move through the preview content while leaving the selected session unchanged.",
    ),
];

const VIEWER_ITEMS: [HelpItem; 27] = [
    HelpItem::new(
        "^T / Enter d",
        "trash session",
        "Move the current session to AICS trash and close the viewer with `Ctrl+T` or `Enter` followed by `d`. Trashing a session that's already in the trash permanently deletes it.",
    ),
    HelpItem::new("Left click", "select one block", "Select one whole message, tool event, summary, context, or metrics block. Clicking empty conversation space clears selection."),
    HelpItem::new("Ctrl+click (+Alt)", "toggle block selection", "`Ctrl+click` or `Alt+Ctrl+click` adds or removes a block and sets the range anchor. These shortcuts require your terminal to forward modified mouse events."),
    HelpItem::new("Shift+click (+Alt)", "select block range", "`Shift+click` or `Alt+Shift+click` replaces the selection with the range from the anchor through the clicked block. Subsequent range clicks reuse the anchor. With no anchor, the clicked block is selected. These shortcuts require your terminal to forward modified mouse events."),
    HelpItem::new("Ctrl+Shift+click (+Alt)", "add block range", "`Ctrl+Shift+click` or `Alt+Ctrl+Shift+click` adds all visible blocks from the anchor through the clicked block, including those offscreen. These shortcuts require your terminal to forward modified mouse events."),
    HelpItem::new("Alt+C", "copy selected blocks as Markdown", "Copy selected blocks in conversation order, preserving source Markdown and respecting display filters. The selection remains after copying."),
    HelpItem::new("^F", "apply filters and return to viewer", "Apply or save filters and return to the same session. Display filters deselect blocks they hide.\n\nIf search filters exclude the session, **Keep session open** is selected by default. Use `Tab` and `Enter` to make a choice, or press `K` to keep the session open or `C` to close it. `Space` or `R` toggles **Remember my choice**. `Esc` keeps the session open for now."),
    HelpItem::new(
        "^L",
        "open this help",
        "Open help on the **Viewer** tab. Type in the help filter to find a shortcut, or press `Tab` to switch to the **Session List** tab.",
    ),
    HelpItem::new(
        "Esc",
        "close viewer",
        "Close the viewer and return to the session list.",
    ),
    HelpItem::new(
        "Enter",
        "open actions menu",
        "Open the session actions menu while either Search or Find is focused. Cancelling actions returns to the same viewer state.",
    ),
    HelpItem::new(
        "Type",
        "edit Search or Find",
        "Start typing to edit the focused box.\n\n- **Search** starts with the current session-list query. Edits update this viewer's query highlights.\n- **Find** starts focused and searches the text displayed in the full viewer.",
    ),
    HelpItem::new(
        "^N",
        "next match",
        "Jump to the next occurrence for the focused Search or Find box, including separate occurrences on the same row. Navigation wraps at the last occurrence.",
    ),
    HelpItem::new(
        "^P",
        "previous match",
        "Jump to the previous occurrence for the focused Search or Find box. Navigation wraps at the first occurrence.",
    ),
    HelpItem::new(
        "^U / ^E",
        "edit line",
        "In the focused box, `Ctrl+U` clears back to the start of the line and `Ctrl+E` moves the cursor to the end.",
    ),
    HelpItem::new("Tab / Shift+Tab", "switch Search and Find", "Use `Tab`, `Shift+Tab`, or click a box to focus it. Both highlight sets stay visible. `Ctrl+N` and `Ctrl+P` navigate matches for the focused box."),
    HelpItem::new("Alt+R", "toggle Find regex", "Switch between **Substring** and **Regex** with `Alt+R` while **Find** is focused, or click the mode label.\n\nFind uses Rust regex syntax. Matches can span lines and blocks or be zero-width. An invalid regex shows an error and clears previous Find highlights."),
    HelpItem::new("Alt+I", "toggle Find case sensitivity", "**Find** ignores case by default. Toggle case sensitivity with `Alt+I` while **Find** is focused, or click the **Ignore case** / **Case** label."),
    HelpItem::new("(?j) / (?-j)", "Find jump while typing", "Start a **Find** expression with `(?j)` to jump to matches as you type or `(?-j)` to keep the current scroll position. With multiple directives, the last one wins. Set the default in **Settings**.\n\nTo search for a leading directive literally, use `\\(?j)` in **Substring** mode or `\\(\\?j\\)` in **Regex** mode."),
    HelpItem::new(
        "Shift ↑",
        "jump to previous message/event",
        "Jump to the previous message or event boundary in the viewer, with wraparound at the ends.",
    ),
    HelpItem::new(
        "Shift ↓",
        "jump to next message/event",
        "Jump to the next message or event boundary in the viewer, with wraparound at the ends.",
    ),
    HelpItem::new(
        "^Shift ↑",
        "jump to previous user message",
        "Jump backward to the previous user-authored message, skipping assistant messages, tool calls, and tool results.",
    ),
    HelpItem::new(
        "^Shift ↓",
        "jump to next user message",
        "Jump forward to the next user-authored message, skipping assistant messages, tool calls, and tool results.",
    ),
    HelpItem::new(
        "↑ / ↓",
        "scroll line",
        "Scroll the viewer one line at a time.",
    ),
    HelpItem::new(
        "PgUp / PgDn",
        "scroll page",
        "Scroll the full conversation by a page at a time.",
    ),
    HelpItem::new(
        "Home",
        "jump to top",
        "Jump to the top of the viewer.",
    ),
    HelpItem::new(
        "End",
        "jump to bottom",
        "Jump to the bottom of the viewer.",
    ),
    HelpItem::new(
        "Mouse",
        "scroll viewer",
        "Use the mouse wheel over the viewer body to scroll the conversation without leaving the modal.",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTab {
    SessionList,
    Viewer,
}

impl HelpTab {
    fn label(self) -> &'static str {
        match self {
            Self::SessionList => "Session List",
            Self::Viewer => "Viewer",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::SessionList => "Session List Hotkeys",
            Self::Viewer => "Viewer Hotkeys",
        }
    }

    fn items(self) -> &'static [HelpItem] {
        match self {
            Self::SessionList => &SESSION_LIST_ITEMS,
            Self::Viewer => &VIEWER_ITEMS,
        }
    }
}

#[derive(Clone, Copy)]
struct HelpItem {
    key: &'static str,
    short: &'static str,
    detail: &'static str,
}

impl HelpItem {
    const fn new(key: &'static str, short: &'static str, detail: &'static str) -> Self {
        Self { key, short, detail }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpOutcome {
    Stay,
    Close,
}

pub struct HelpModalState {
    tab: RingCursor<HelpTab>,
    selected: usize,
    detail_scroll: u16,
    filter: TextArea<'static>,
}

impl fmt::Debug for HelpModalState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HelpModalState")
            .field("tab", &self.tab)
            .field("selected", &self.selected)
            .field("detail_scroll", &self.detail_scroll)
            .field("filter", &self.filter_text())
            .finish()
    }
}

impl HelpModalState {
    pub fn new(tab: HelpTab) -> Self {
        Self {
            tab: help_tab_cursor(tab),
            selected: 0,
            detail_scroll: 0,
            filter: build_filter_input(),
        }
    }

    pub fn tab(&self) -> HelpTab {
        *self.tab.current()
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> HelpOutcome {
        match key.code {
            KeyCode::Esc if self.filter_text().is_empty() => return HelpOutcome::Close,
            KeyCode::Esc => self.clear_filter(),
            KeyCode::Tab => self.switch_tab(true),
            KeyCode::BackTab => self.switch_tab(false),
            KeyCode::Up if key.modifiers == KeyModifiers::SHIFT => self.scroll_detail(-1),
            KeyCode::Down if key.modifiers == KeyModifiers::SHIFT => self.scroll_detail(1),
            KeyCode::PageUp if key.modifiers == KeyModifiers::SHIFT => {
                self.scroll_detail(-PAGE_STEP)
            }
            KeyCode::PageDown if key.modifiers == KeyModifiers::SHIFT => {
                self.scroll_detail(PAGE_STEP)
            }
            KeyCode::Up | KeyCode::Char('k') if key.modifiers.is_empty() => {
                self.move_selection(-1);
            }
            KeyCode::Down | KeyCode::Char('j') if key.modifiers.is_empty() => {
                self.move_selection(1);
            }
            KeyCode::PageUp => self.move_selection(-PAGE_STEP),
            KeyCode::PageDown => self.move_selection(PAGE_STEP),
            KeyCode::Home => self.select_item(0),
            KeyCode::End => self.select_item(self.filtered_items().len().saturating_sub(1)),
            KeyCode::Enter => {}
            KeyCode::Char('m') if key.modifiers.contains(KeyModifiers::CONTROL) => {}
            _ => {
                if self.filter.input(key) {
                    self.collapse_filter_to_single_line();
                    self.select_item(0);
                }
            }
        }
        HelpOutcome::Stay
    }

    pub fn handle_mouse(
        &mut self,
        area: Rect,
        kind: MouseEventKind,
        column: u16,
        row: u16,
    ) -> HelpOutcome {
        let [left_area, right_area] = split_help_columns(help_popup_area(area));
        let [tabs, _, list, _] = hotkey_left_chunks(left_area);
        match kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(tab) = tab_at_position(tabs, column, row) {
                    self.select_tab(tab);
                } else if let Some(index) = self.hotkey_index_at_position(list, column, row) {
                    self.select_item(index);
                }
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let delta = if kind == MouseEventKind::ScrollDown {
                    MOUSE_SCROLL_STEP
                } else {
                    -MOUSE_SCROLL_STEP
                };
                if contains(right_area, column, row) {
                    self.scroll_detail(delta);
                } else if contains(list, column, row) {
                    self.move_selection(delta);
                }
            }
            _ => {}
        }
        HelpOutcome::Stay
    }

    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        let popup = help_popup_area(area);
        frame.render_widget(Clear, popup);

        let [left_area, right_area] = split_help_columns(popup);

        let left_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_style(true))
            .title(block_title(self.tab.current().title()));
        frame.render_widget(left_block, left_area);

        let left_chunks = hotkey_left_chunks(left_area);
        frame.render_widget(Paragraph::new(self.render_tabs(theme)), left_chunks[0]);

        self.configure_filter_widget(theme);
        frame.render_widget(&self.filter, left_chunks[1]);

        let filtered = self.filtered_items();
        let max_rows = left_chunks[2].height as usize;
        let (start, end) = visible_window(filtered.len(), self.selected, max_rows);
        let rows = if filtered.is_empty() {
            vec![Line::from(Span::styled(
                "No matching keys",
                Style::default().fg(theme.muted),
            ))]
        } else {
            filtered[start..end]
                .iter()
                .enumerate()
                .map(|(visible_index, item)| {
                    let absolute_index = start + visible_index;
                    let selected = absolute_index == self.selected;
                    let prefix = if selected { "›" } else { " " };
                    let style = if selected {
                        Style::default()
                            .fg(theme.text)
                            .bg(theme.selection)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(theme.text)
                    };
                    Line::from(vec![
                        Span::styled(prefix, style),
                        Span::styled(format!("{:<HELP_KEY_COLUMN_WIDTH$} ", item.key), style),
                        Span::styled(item.short, style),
                    ])
                })
                .collect::<Vec<_>>()
        };
        frame.render_widget(Paragraph::new(rows), left_chunks[2]);
        keymap_hint::render(frame, left_chunks[3], &HELP_HINTS, theme, "");

        let right_block = Block::default()
            .borders(Borders::TOP | Borders::RIGHT | Borders::BOTTOM)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_style(false));
        frame.render_widget(right_block, right_area);

        let right_inner = padded_inner(right_area);
        let desc_chunks = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .split(right_inner);

        let item = filtered.get(self.selected);
        let title = if let Some(item) = item {
            Line::from(vec![
                Span::styled(
                    item.key,
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("  ", Style::default()),
                Span::styled(
                    item.short,
                    Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
                ),
            ])
        } else {
            Line::from(Span::styled(
                "No matching keys",
                Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
            ))
        };
        frame.render_widget(Paragraph::new(title), desc_chunks[0]);

        let sep_width = desc_chunks[1].width as usize;
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "─".repeat(sep_width),
                Style::default().fg(theme.border),
            ))),
            desc_chunks[1],
        );

        let description = item.map_or(
            "Press `Esc` to clear the filter, then `Esc` again to close help.",
            |item| item.detail,
        );
        let body = desc_chunks[2];
        let paragraph = Paragraph::new(render_help_markdown(description, theme, body.width))
            .wrap(Wrap { trim: false });
        let rows = paragraph.line_count(body.width);
        let show_hint = rows > usize::from(body.height) && body.height > 1;
        let [body, hint] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(u16::from(show_hint))])
                .areas(body);
        let max_scroll = rows.saturating_sub(usize::from(body.height));
        self.detail_scroll = usize::from(self.detail_scroll).min(max_scroll) as u16;
        frame.render_widget(paragraph.scroll((self.detail_scroll, 0)), body);
        keymap_hint::render(frame, hint, &DETAIL_HINTS, theme, "");
    }

    fn switch_tab(&mut self, forward: bool) {
        if forward {
            self.tab.move_next();
        } else {
            self.tab.move_prev();
        }
        self.select_item(0);
    }

    fn select_tab(&mut self, tab: HelpTab) {
        if self.tab.set(&tab) {
            self.select_item(0);
        }
    }

    fn select_item(&mut self, index: usize) {
        self.selected = index;
        self.detail_scroll = 0;
    }

    fn move_selection(&mut self, delta: i16) {
        let last = self.filtered_items().len().saturating_sub(1);
        let index = self
            .selected
            .saturating_add_signed(isize::from(delta))
            .min(last);
        if index != self.selected {
            self.select_item(index);
        }
    }

    fn scroll_detail(&mut self, delta: i16) {
        self.detail_scroll = self.detail_scroll.saturating_add_signed(delta);
    }

    fn filtered_items(&self) -> Vec<&'static HelpItem> {
        let filter = self.filter_text().trim().to_ascii_lowercase();
        self.tab
            .current()
            .items()
            .iter()
            .filter(|item| {
                filter.is_empty()
                    || item.key.to_ascii_lowercase().contains(&filter)
                    || item.short.to_ascii_lowercase().contains(&filter)
                    || item.detail.to_ascii_lowercase().contains(&filter)
            })
            .collect()
    }

    fn hotkey_index_at_position(&self, list: Rect, column: u16, row: u16) -> Option<usize> {
        if !contains(list, column, row) {
            return None;
        }
        let filtered = self.filtered_items();
        let max_rows = list.height as usize;
        let (start, end) = visible_window(filtered.len(), self.selected, max_rows);
        let index = start + (row - list.y) as usize;
        (index < end).then_some(index)
    }

    fn filter_text(&self) -> &str {
        self.filter
            .lines()
            .first()
            .map(String::as_str)
            .unwrap_or("")
    }

    fn clear_filter(&mut self) {
        self.filter = build_filter_input();
        self.select_item(0);
    }

    fn collapse_filter_to_single_line(&mut self) {
        let joined = self.filter.lines().join(" ");
        if self.filter.lines().len() > 1 {
            self.filter = build_filter_input();
            if !joined.is_empty() {
                self.filter.insert_str(joined);
            }
        }
    }

    fn configure_filter_widget(&mut self, theme: &Theme) {
        self.filter.set_style(Style::default().fg(theme.text));
        self.filter.set_cursor_line_style(Style::default());
        self.filter.set_cursor_style(
            Style::default()
                .fg(theme.list_body_bg)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        );
        self.filter
            .set_placeholder_style(Style::default().fg(theme.muted_greater));
        self.filter.set_block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(theme.border_style(true)),
        );
    }

    fn render_tabs(&self, theme: &Theme) -> Line<'static> {
        let mut spans = vec![Span::raw(" ")];
        for (index, tab) in HELP_TABS.into_iter().enumerate() {
            if index > 0 {
                spans.push(Span::styled("  ", Style::default().fg(theme.muted)));
            }
            let selected = self.tab == tab;
            let style = if selected {
                Style::default()
                    .fg(theme.text)
                    .bg(theme.selection)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.muted)
            };
            spans.push(Span::styled(format!(" {} ", tab.label()), style));
        }
        Line::from(spans)
    }
}

fn build_filter_input() -> TextArea<'static> {
    let mut filter = TextArea::default();
    filter.set_cursor_line_style(Style::default());
    filter.set_placeholder_text("type to filter");
    filter
}

fn help_popup_area(area: Rect) -> Rect {
    layout::centered_rect(area, 80, 72)
}

fn hotkey_left_chunks(left_area: Rect) -> [Rect; 4] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(2),
    ])
    .areas(padded_inner(left_area))
}

fn tab_at_position(area: Rect, column: u16, row: u16) -> Option<HelpTab> {
    HELP_TABS.into_iter().find(|tab| {
        tab_span(area, *tab)
            .is_some_and(|(start, end)| row == area.y && column >= start && column < end)
    })
}

fn tab_span(area: Rect, target: HelpTab) -> Option<(u16, u16)> {
    let mut cursor = area.x.saturating_add(1);
    for (index, tab) in HELP_TABS.into_iter().enumerate() {
        if index > 0 {
            cursor = cursor.saturating_add(2);
        }
        let width = (tab.label().len() as u16).saturating_add(2);
        let start = cursor;
        let end = cursor.saturating_add(width).min(area.right());
        if tab == target {
            return Some((start, end));
        }
        cursor = cursor.saturating_add(width);
    }
    None
}

fn contains(area: Rect, column: u16, row: u16) -> bool {
    column >= area.x && column < area.right() && row >= area.y && row < area.bottom()
}

fn help_tab_cursor(selected: HelpTab) -> RingCursor<HelpTab> {
    let mut cursor = RingCursor::new(HELP_TABS.to_vec());
    assert!(cursor.set(&selected));
    cursor
}

fn padded_inner(area: Rect) -> Rect {
    Rect {
        x: area.x.saturating_add(1),
        y: area.y.saturating_add(1),
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    }
}

fn split_help_columns(area: Rect) -> [Rect; 2] {
    let left_width = preferred_left_panel_width(area.width);
    let columns =
        Layout::horizontal([Constraint::Length(left_width), Constraint::Min(0)]).split(area);
    [columns[0], columns[1]]
}

fn preferred_left_panel_width(total_width: u16) -> u16 {
    if total_width == 0 {
        return 0;
    }

    if total_width >= LEFT_PANEL_PREFERRED_WIDTH + RIGHT_PANEL_MIN_WIDTH {
        return LEFT_PANEL_PREFERRED_WIDTH;
    }

    total_width.saturating_sub(RIGHT_PANEL_MIN_WIDTH).max(1)
}

fn visible_window(total: usize, selected: usize, max_rows: usize) -> (usize, usize) {
    if total == 0 {
        return (0, 0);
    }
    let max_rows = max_rows.max(1);
    let mut start = 0usize;
    if selected >= max_rows {
        start = selected + 1 - max_rows;
    }
    let end = (start + max_rows).min(total);
    (start, end)
}

#[cfg(test)]
fn help_item_summary_text(item: &HelpItem) -> String {
    format!("{:<HELP_KEY_COLUMN_WIDTH$} {}", item.key, item.short)
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
    use ratatui::layout::Rect;
    use ratatui::style::Modifier;

    use crate::tui::{markdown::render_help_markdown, theme::Theme};

    use super::{
        help_item_summary_text, help_popup_area, hotkey_left_chunks, preferred_left_panel_width,
        split_help_columns, tab_span, HelpItem, HelpModalState, HelpOutcome, HelpTab,
        LEFT_PANEL_PREFERRED_WIDTH, RIGHT_PANEL_MIN_CONTENT_WIDTH, RIGHT_PANEL_MIN_WIDTH,
        SEARCH_HELP,
    };

    #[test]
    fn esc_clears_filter_before_closing() {
        let mut help = HelpModalState::new(HelpTab::SessionList);
        help.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE));

        assert_eq!(
            help.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            HelpOutcome::Stay
        );
        assert_eq!(help.filter_text(), "");

        assert_eq!(
            help.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            HelpOutcome::Close
        );
    }

    #[test]
    fn tab_switches_help_tabs() {
        let mut help = HelpModalState::new(HelpTab::SessionList);

        help.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(help.tab(), HelpTab::Viewer);

        help.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(help.tab(), HelpTab::SessionList);

        help.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(help.tab(), HelpTab::Viewer);

        help.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(help.tab(), HelpTab::SessionList);
    }

    #[test]
    fn clicking_help_tab_switches_tab() {
        let mut help = HelpModalState::new(HelpTab::SessionList);
        let area = Rect::new(0, 0, 120, 40);
        let [left, _] = split_help_columns(help_popup_area(area));
        let tabs = hotkey_left_chunks(left)[0];
        let (start, _) = tab_span(tabs, HelpTab::Viewer).expect("viewer tab span");

        help.handle_mouse(area, MouseEventKind::Down(MouseButton::Left), start, tabs.y);

        assert_eq!(help.tab(), HelpTab::Viewer);
        assert_eq!(help.selected, 0);
    }

    #[test]
    fn clicking_help_item_selects_visible_row() {
        let mut help = HelpModalState::new(HelpTab::SessionList);
        let area = Rect::new(0, 0, 120, 40);
        let [left, _] = split_help_columns(help_popup_area(area));
        let list = hotkey_left_chunks(left)[2];

        help.handle_mouse(
            area,
            MouseEventKind::Down(MouseButton::Left),
            list.x,
            list.y + 2,
        );

        assert_eq!(help.selected, 2);
    }

    #[test]
    fn scroll_details_without_moving_selection() {
        let mut help = HelpModalState::new(HelpTab::SessionList);
        let area = Rect::new(0, 0, 120, 40);
        let [_, right] = split_help_columns(help_popup_area(area));

        help.handle_mouse(area, MouseEventKind::ScrollDown, right.x, right.y);
        assert_eq!(help.detail_scroll, 3);

        help.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT));
        assert_eq!(help.detail_scroll, 4);
        assert_eq!(help.selected, 0);

        help.handle_mouse(area, MouseEventKind::ScrollUp, right.x, right.y);
        assert_eq!(help.detail_scroll, 1);

        help.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(help.selected, 1);
        assert_eq!(help.detail_scroll, 0);
    }

    #[test]
    fn search_help_is_the_first_topic_and_matches_modifier_filters() {
        let mut help = HelpModalState::new(HelpTab::SessionList);
        assert_eq!(help.filtered_items()[help.selected].key, "Search");

        for ch in "wd:".chars() {
            help.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }

        assert_eq!(help.filtered_items().len(), 1);
        assert_eq!(help.filtered_items()[help.selected].key, "Search");
    }

    #[test]
    fn search_help_renders_headings_and_modifiers_at_different_widths() {
        let theme = Theme::default();
        for width in [13, 26, 58] {
            let text = render_help_markdown(SEARCH_HELP, &theme, width);
            for heading in ["The Basics", "Search modifiers", "Additional information"] {
                assert!(text.lines.iter().flat_map(|line| &line.spans).any(|span| {
                    span.content == heading && span.style.add_modifier.contains(Modifier::BOLD)
                }));
            }
            for prefix in [
                "wd:",
                "user:",
                "agent:",
                "toolcall:",
                "toolresult:",
                "dirs:",
                "files:",
                "paths:",
                "visible:",
                "hidden:",
                "all:",
            ] {
                assert!(text.lines.iter().any(|line| {
                    line.spans.first().is_some_and(|span| {
                        span.content == prefix && span.style.fg == Some(theme.highlight)
                    }) && (width == 13 || line.width() <= usize::from(width))
                }));
            }
        }
    }

    #[test]
    fn filtering_restricts_visible_entries() {
        let mut help = HelpModalState::new(HelpTab::Viewer);
        for ch in "mouse".chars() {
            help.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }

        let items = help.filtered_items();
        assert_eq!(
            items.iter().map(|item| item.key).collect::<Vec<_>>(),
            [
                "Ctrl+click (+Alt)",
                "Shift+click (+Alt)",
                "Ctrl+Shift+click (+Alt)",
                "Mouse"
            ]
        );
    }

    #[test]
    fn help_item_summary_keeps_space_after_full_width_key() {
        let item = HelpItem::new(
            "Double click",
            "view session",
            "Double-click a session card in the result list.",
        );

        assert_eq!(help_item_summary_text(&item), "Double click view session");
    }

    #[test]
    fn right_panel_absorbs_shrink_until_minimum_content_width() {
        let total_width = LEFT_PANEL_PREFERRED_WIDTH + RIGHT_PANEL_MIN_WIDTH + 7;
        assert_eq!(
            preferred_left_panel_width(total_width),
            LEFT_PANEL_PREFERRED_WIDTH
        );

        let [left, right] = split_help_columns(Rect::new(0, 0, total_width, 20));
        assert_eq!(left.width, LEFT_PANEL_PREFERRED_WIDTH);
        assert_eq!(right.width, total_width - LEFT_PANEL_PREFERRED_WIDTH);
        assert!(right.width.saturating_sub(3) >= RIGHT_PANEL_MIN_CONTENT_WIDTH);
    }

    #[test]
    fn left_panel_shrinks_after_right_panel_hits_minimum_width() {
        let total_width = LEFT_PANEL_PREFERRED_WIDTH + RIGHT_PANEL_MIN_WIDTH - 4;
        let [left, right] = split_help_columns(Rect::new(0, 0, total_width, 20));

        assert_eq!(right.width, RIGHT_PANEL_MIN_WIDTH);
        assert_eq!(left.width, total_width - RIGHT_PANEL_MIN_WIDTH);
    }
}

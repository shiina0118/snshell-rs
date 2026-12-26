use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::{Dimensions, Scroll},
    index::{Column, Line},
    term::{Config as TermConfig, TermMode, cell::Flags},
    vte::ansi::{Color, NamedColor, Processor},
};

#[derive(Clone, Copy, Debug)]
pub struct TermDimensions {
    pub cols: usize,
    pub rows: usize,
}

impl TermDimensions {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols: cols.max(20),
            rows: rows.max(5),
        }
    }
}

impl Dimensions for TermDimensions {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

#[derive(Debug, Clone)]
enum ProxyEvent {
    PtyWrite(String),
    Title(String),
    Exit,
}

#[derive(Clone, Default)]
struct ProxyListener {
    queue: Arc<Mutex<Vec<ProxyEvent>>>,
}

impl EventListener for ProxyListener {
    fn send_event(&self, event: Event) {
        let mapped = match event {
            Event::PtyWrite(s) => Some(ProxyEvent::PtyWrite(s)),
            Event::Title(t) => Some(ProxyEvent::Title(t)),
            Event::Exit => Some(ProxyEvent::Exit),
            _ => None,
        };
        if let Some(ev) = mapped
            && let Ok(mut q) = self.queue.lock()
        {
            q.push(ev);
        }
    }
}

/// Coalesced styled text run within a single visible terminal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub fg: [u8; 3],
    pub bg: Option<[u8; 3]>,
    pub bold: bool,
    pub underline: bool,
    pub is_cursor: bool,
    pub is_selected: bool,
}

#[derive(Debug, Clone)]
pub struct RenderedRow {
    pub spans: Vec<StyledSpan>,
}

#[derive(Debug, Clone)]
pub struct TerminalRenderSnapshot {
    pub rows: Vec<RenderedRow>,
    pub display_offset: usize,
    pub title: Option<String>,
    pub detected_cwd: Option<String>,
    pub has_selection: bool,
}

/// Grid-relative selection coordinate (`line` can be negative in scrollback history).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GridSelectionPoint {
    pub line: i32,
    pub col: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TerminalSelection {
    anchor: GridSelectionPoint,
    head: GridSelectionPoint,
    active: bool,
}

impl TerminalSelection {
    fn ordered_bounds(&self) -> Option<(GridSelectionPoint, GridSelectionPoint)> {
        if !self.active {
            return None;
        }
        if self.anchor <= self.head {
            Some((self.anchor, self.head))
        } else {
            Some((self.head, self.anchor))
        }
    }

    fn contains(&self, line: i32, col: usize) -> bool {
        let Some((start, end)) = self.ordered_bounds() else {
            return false;
        };
        let pt = GridSelectionPoint { line, col };
        pt >= start && pt <= end
    }
}

/// Real VTE / xterm-256color state machine powered by `alacritty_terminal::Term`.
pub struct VteTerminalEngine {
    term: Term<ProxyListener>,
    processor: Processor,
    events: Arc<Mutex<Vec<ProxyEvent>>>,
    cols: u16,
    rows: u16,
    last_title: Option<String>,
    detected_cwd: Option<String>,
    selection: Option<TerminalSelection>,
}

impl VteTerminalEngine {
    pub fn new(cols: u16, rows: u16, scrollback: usize) -> Self {
        let events = Arc::new(Mutex::new(Vec::new()));
        let proxy = ProxyListener {
            queue: events.clone(),
        };
        let cfg = TermConfig {
            scrolling_history: scrollback,
            ..TermConfig::default()
        };
        let dims = TermDimensions::new(cols as usize, rows as usize);
        let term = Term::new(cfg, &dims, proxy);
        Self {
            term,
            processor: Processor::new(),
            events,
            cols,
            rows,
            last_title: None,
            detected_cwd: None,
            selection: None,
        }
    }

    pub fn dimensions(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    pub fn app_cursor_mode(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    pub fn bracketed_paste_mode(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn alt_screen_mode(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    pub fn detected_cwd(&self) -> Option<&str> {
        self.detected_cwd.as_deref()
    }

    pub fn has_selection(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| s.active)
    }

    pub fn clear_selection(&mut self) -> bool {
        let had_active = self.has_selection();
        self.selection = None;
        had_active
    }

    fn viewport_to_grid_point(&self, view_row: usize, col: usize) -> GridSelectionPoint {
        let grid = self.term.grid();
        let screen_lines = grid.screen_lines();
        let num_cols = grid.columns();
        let clamped_row = view_row.min(screen_lines.saturating_sub(1));
        let mut clamped_col = col.min(num_cols.saturating_sub(1));

        let line_ix = clamped_row as i32 - grid.display_offset() as i32;
        let top = grid.topmost_line().0;
        let bottom = grid.bottommost_line().0;
        let safe_line = line_ix.clamp(top, bottom);

        let row_ref = &grid[Line(safe_line)];
        if clamped_col > 0
            && row_ref[Column(clamped_col)]
                .flags
                .contains(Flags::WIDE_CHAR_SPACER)
        {
            clamped_col -= 1;
        }

        GridSelectionPoint {
            line: safe_line,
            col: clamped_col,
        }
    }

    /// Starts a potential drag selection anchor at `(view_row, col)` (inactive until dragged).
    pub fn begin_selection(&mut self, view_row: usize, col: usize) -> bool {
        let had_active = self.has_selection();
        let pt = self.viewport_to_grid_point(view_row, col);
        self.selection = Some(TerminalSelection {
            anchor: pt,
            head: pt,
            active: false,
        });
        had_active
    }

    /// Extends an ongoing drag or Shift-click selection to `(view_row, col)`.
    pub fn extend_selection(
        &mut self,
        view_row: usize,
        col: usize,
        allow_single_cell: bool,
    ) -> bool {
        let pt = self.viewport_to_grid_point(view_row, col);
        let prev = self.selection;
        let next = match self.selection {
            Some(mut sel) => {
                sel.head = pt;
                if sel.anchor != sel.head || allow_single_cell {
                    sel.active = true;
                }
                sel
            }
            None => TerminalSelection {
                anchor: pt,
                head: pt,
                active: allow_single_cell,
            },
        };
        self.selection = Some(next);
        prev != self.selection
    }

    /// Double-click word selection (automatically groups IPs, POSIX paths, URLs, identifiers).
    pub fn select_word_at(&mut self, view_row: usize, col: usize) -> bool {
        let pt = self.viewport_to_grid_point(view_row, col);
        let grid = self.term.grid();
        let num_cols = grid.columns();
        if num_cols == 0 {
            return false;
        }

        let row_ref = &grid[Line(pt.line)];
        let target_ch = normalize_cell_char(row_ref[Column(pt.col)].c);
        let target_class = char_word_class(target_ch);

        let mut left = pt.col;
        while left > 0 {
            let mut probe = left - 1;
            if probe > 0
                && row_ref[Column(probe)]
                    .flags
                    .contains(Flags::WIDE_CHAR_SPACER)
            {
                probe -= 1;
            }
            let ch = normalize_cell_char(row_ref[Column(probe)].c);
            if char_word_class(ch) == target_class {
                left = probe;
            } else {
                break;
            }
        }

        let mut right = pt.col;
        loop {
            let step = if row_ref[Column(right)].flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            let probe = right + step;
            if probe >= num_cols {
                break;
            }
            let ch = normalize_cell_char(row_ref[Column(probe)].c);
            if char_word_class(ch) == target_class {
                right = probe;
            } else {
                break;
            }
        }

        let next = TerminalSelection {
            anchor: GridSelectionPoint {
                line: pt.line,
                col: left,
            },
            head: GridSelectionPoint {
                line: pt.line,
                col: right,
            },
            active: true,
        };
        let changed = self.selection != Some(next);
        self.selection = Some(next);
        changed
    }

    /// Triple-click logical line selection (follows soft-wrapped `WRAPLINE` rows automatically).
    pub fn select_line_at(&mut self, view_row: usize) -> bool {
        let pt = self.viewport_to_grid_point(view_row, 0);
        let grid = self.term.grid();
        let num_cols = grid.columns();
        if num_cols == 0 {
            return false;
        }
        let top = grid.topmost_line().0;
        let bottom = grid.bottommost_line().0;
        let last_col = num_cols - 1;

        let mut start_line = pt.line;
        while start_line > top {
            let prev_row = &grid[Line(start_line - 1)];
            if prev_row[Column(last_col)].flags.contains(Flags::WRAPLINE) {
                start_line -= 1;
            } else {
                break;
            }
        }

        let mut end_line = pt.line;
        while end_line < bottom {
            let cur_row = &grid[Line(end_line)];
            if cur_row[Column(last_col)].flags.contains(Flags::WRAPLINE) {
                end_line += 1;
            } else {
                break;
            }
        }

        let next = TerminalSelection {
            anchor: GridSelectionPoint {
                line: start_line,
                col: 0,
            },
            head: GridSelectionPoint {
                line: end_line,
                col: last_col,
            },
            active: true,
        };
        let changed = self.selection != Some(next);
        self.selection = Some(next);
        changed
    }

    /// Extracts selected text from the terminal grid & scrollback buffer.
    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection.as_ref()?.ordered_bounds()?;
        let grid = self.term.grid();
        let num_cols = grid.columns();
        if num_cols == 0 {
            return None;
        }

        let top = grid.topmost_line().0;
        let bottom = grid.bottommost_line().0;
        if end.line < top || start.line > bottom {
            return None;
        }

        let first_line = start.line.max(top);
        let last_line = end.line.min(bottom);
        let mut out = String::new();

        for line_ix in first_line..=last_line {
            let row_ref = &grid[Line(line_ix)];
            let col_start = if line_ix == start.line {
                start.col.min(num_cols - 1)
            } else {
                0
            };
            let col_end = if line_ix == end.line {
                end.col.min(num_cols - 1)
            } else {
                num_cols - 1
            };

            let mut line_buf = String::new();
            for col_ix in col_start..=col_end {
                let cell = &row_ref[Column(col_ix)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                line_buf.push(normalize_cell_char(cell.c));
                if let Some(zw) = cell.zerowidth() {
                    for z in zw {
                        line_buf.push(*z);
                    }
                }
            }

            let is_wrapped = col_end == num_cols - 1
                && row_ref[Column(num_cols - 1)]
                    .flags
                    .contains(Flags::WRAPLINE);

            if is_wrapped && line_ix < last_line {
                out.push_str(&line_buf);
            } else {
                let trimmed = line_buf.trim_end_matches(' ');
                out.push_str(trimmed);
                if line_ix < last_line {
                    out.push('\n');
                }
            }
        }

        if out.is_empty() { None } else { Some(out) }
    }

    /// Feeds raw PTY / SSH stdout bytes into the VTE state machine and returns any DSR/DA replies.
    pub fn feed_bytes(&mut self, bytes: &[u8]) -> (Vec<String>, bool) {
        if let Ok(utf8) = std::str::from_utf8(bytes) {
            if let Some(osc7_cwd) = extract_osc7_path(utf8) {
                self.detected_cwd = Some(osc7_cwd);
            }
        }

        self.processor.advance(&mut self.term, bytes);

        let mut replies = Vec::new();
        let mut exited = false;
        if let Ok(mut q) = self.events.lock() {
            for ev in q.drain(..) {
                match ev {
                    ProxyEvent::PtyWrite(s) => replies.push(s),
                    ProxyEvent::Title(t) => {
                        if let Some(path) = extract_path_from_title(&t) {
                            self.detected_cwd = Some(path);
                        }
                        self.last_title = Some(t);
                    }
                    ProxyEvent::Exit => exited = true,
                }
            }
        }
        (replies, exited)
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(20);
        let rows = rows.max(5);
        if self.cols == cols && self.rows == rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.selection = None;
        self.term
            .resize(TermDimensions::new(cols as usize, rows as usize));
    }

    pub fn scroll_lines(&mut self, delta: i32) {
        if delta != 0 {
            self.term.scroll_display(Scroll::Delta(delta));
        }
    }

    pub fn scroll_to_bottom(&mut self) {
        if self.term.grid().display_offset() > 0 {
            self.term.scroll_display(Scroll::Bottom);
        }
    }

    /// Snapshots visible grid rows & cursor into compact styled runs for GPUI rendering.
    pub fn snapshot(&self, is_dark: bool) -> TerminalRenderSnapshot {
        let grid = self.term.grid();
        let display_offset = grid.display_offset();
        let screen_lines = grid.screen_lines();
        let num_cols = grid.columns();
        let show_cursor =
            display_offset == 0 && self.term.mode().contains(TermMode::SHOW_CURSOR);
        let cursor_pt = grid.cursor.point;
        let active_sel = self.selection.filter(|s| s.active);

        let default_fg = if is_dark {
            [238, 238, 238]
        } else {
            [18, 18, 18]
        };
        let default_bg = if is_dark {
            [9, 9, 9]
        } else {
            [255, 255, 255]
        };
        let sel_fg = if is_dark {
            [252, 252, 252]
        } else {
            [12, 18, 32]
        };
        let sel_bg = if is_dark {
            [42, 82, 138]
        } else {
            [191, 219, 254]
        };

        let mut rows = Vec::with_capacity(screen_lines);

        for view_row in 0..screen_lines {
            let grid_line = Line(view_row as i32 - display_offset as i32);
            let row_ref = &grid[grid_line];

            let mut spans: Vec<StyledSpan> = Vec::new();

            for col_ix in 0..num_cols {
                let cell = &row_ref[Column(col_ix)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }

                let is_selected = active_sel.is_some_and(|sel| sel.contains(grid_line.0, col_ix));
                let is_cursor =
                    show_cursor && cursor_pt.line == grid_line && cursor_pt.column.0 == col_ix;
                let bold = cell.flags.contains(Flags::BOLD);
                let underline = cell.flags.intersects(Flags::ALL_UNDERLINES);
                let inverse = cell.flags.contains(Flags::INVERSE);

                let mut fg = resolve_ansi_color(cell.fg, bold, true, is_dark, default_fg, default_bg);
                let mut bg = resolve_bg_color(cell.bg, is_dark, default_fg, default_bg);

                if inverse {
                    let resolved_bg = bg.unwrap_or(default_bg);
                    bg = Some(fg);
                    fg = resolved_bg;
                }

                if is_selected {
                    fg = sel_fg;
                    bg = Some(sel_bg);
                } else if is_cursor {
                    fg = if is_dark { [9, 9, 9] } else { [255, 255, 255] };
                    bg = Some(if is_dark {
                        [235, 235, 235]
                    } else {
                        [23, 23, 23]
                    });
                }

                let ch = normalize_cell_char(cell.c);

                if let Some(last) = spans.last_mut()
                    && last.fg == fg
                    && last.bg == bg
                    && last.bold == bold
                    && last.underline == underline
                    && last.is_cursor == is_cursor
                    && last.is_selected == is_selected
                {
                    last.text.push(ch);
                    if let Some(zw) = cell.zerowidth() {
                        for z in zw {
                            last.text.push(*z);
                        }
                    }
                } else {
                    let mut text = String::with_capacity(8);
                    text.push(ch);
                    if let Some(zw) = cell.zerowidth() {
                        for z in zw {
                            text.push(*z);
                        }
                    }
                    spans.push(StyledSpan {
                        text,
                        fg,
                        bg,
                        bold,
                        underline,
                        is_cursor,
                        is_selected,
                    });
                }
            }

            // Trim trailing unstyled whitespace so horizontal layout stays crisp
            if let Some(last) = spans.last_mut()
                && last.bg.is_none()
                && !last.is_cursor
                && !last.is_selected
                && !last.underline
            {
                let trimmed_len = last.text.trim_end_matches(' ').len();
                last.text.truncate(trimmed_len);
                if last.text.is_empty() {
                    spans.pop();
                }
            }

            rows.push(RenderedRow { spans });
        }

        TerminalRenderSnapshot {
            rows,
            display_offset,
            title: self.last_title.clone(),
            detected_cwd: self.detected_cwd.clone(),
            has_selection: active_sel.is_some(),
        }
    }
}

fn normalize_cell_char(c: char) -> char {
    if c == '\0' { ' ' } else { c }
}

fn char_word_class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric()
        || matches!(
            c,
            '_' | '-' | '.' | '/' | '~' | '@' | ':' | '+' | '%' | '=' | '?'
        )
    {
        1
    } else {
        2
    }
}

/// Thread-safe shared terminal state bridging background SSH PTY I/O threads with GPUI.
pub struct SharedTerminalState {
    pub engine: Mutex<VteTerminalEngine>,
    pub revision: AtomicU64,
    pub exited: AtomicBool,
}

impl SharedTerminalState {
    pub fn new(cols: u16, rows: u16) -> Arc<Self> {
        Arc::new(Self {
            engine: Mutex::new(VteTerminalEngine::new(cols, rows, 10_000)),
            revision: AtomicU64::new(1),
            exited: AtomicBool::new(false),
        })
    }

    pub fn ingest(&self, bytes: &[u8]) -> Vec<String> {
        let mut replies = Vec::new();
        if let Ok(mut eng) = self.engine.lock() {
            let (rep, exited) = eng.feed_bytes(bytes);
            replies = rep;
            if exited {
                self.exited.store(true, Ordering::Release);
            }
        }
        self.revision.fetch_add(1, Ordering::Release);
        replies
    }

    pub fn bump_revision(&self) {
        self.revision.fetch_add(1, Ordering::Release);
    }

    pub fn current_revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
}

fn extract_osc7_path(s: &str) -> Option<String> {
    let idx = s.find("\x1b]7;file://")?;
    let rest = &s[idx + "\x1b]7;file://".len()..];
    let end = rest
        .find('\x07')
        .or_else(|| rest.find("\x1b\\"))?;
    let url_part = &rest[..end];
    let slash_ix = url_part.find('/')?;
    let path = &url_part[slash_ix..];
    if path.starts_with('/') {
        Some(path.to_string())
    } else {
        None
    }
}

fn extract_path_from_title(title: &str) -> Option<String> {
    // Common Linux bash/zsh prompt title: `user@host: /etc/nginx` or `user@host:/var/log`
    let (_, rhs) = title.rsplit_once(':')?;
    let candidate = rhs.trim();
    if candidate.starts_with('/') && !candidate.contains(' ') {
        Some(candidate.to_string())
    } else if candidate == "~" {
        Some("/root".into())
    } else {
        None
    }
}

fn resolve_bg_color(
    color: Color,
    is_dark: bool,
    default_fg: [u8; 3],
    default_bg: [u8; 3],
) -> Option<[u8; 3]> {
    match color {
        Color::Named(NamedColor::Background) => None,
        other => Some(resolve_ansi_color(
            other, false, false, is_dark, default_fg, default_bg,
        )),
    }
}

/// High-contrast modern ANSI color table ensuring vivid legibility on both dark and light canvases.
fn resolve_ansi_color(
    color: Color,
    bold: bool,
    is_fg: bool,
    is_dark: bool,
    default_fg: [u8; 3],
    default_bg: [u8; 3],
) -> [u8; 3] {
    match color {
        Color::Spec(rgb) => [rgb.r, rgb.g, rgb.b],
        Color::Indexed(idx) => resolve_indexed_256(idx, is_dark, default_fg, default_bg),
        Color::Named(named) => {
            let promoted = if bold && is_fg {
                match named {
                    NamedColor::Black => NamedColor::BrightBlack,
                    NamedColor::Red => NamedColor::BrightRed,
                    NamedColor::Green => NamedColor::BrightGreen,
                    NamedColor::Yellow => NamedColor::BrightYellow,
                    NamedColor::Blue => NamedColor::BrightBlue,
                    NamedColor::Magenta => NamedColor::BrightMagenta,
                    NamedColor::Cyan => NamedColor::BrightCyan,
                    NamedColor::White => NamedColor::BrightWhite,
                    other => other,
                }
            } else {
                named
            };
            named_palette(promoted, is_dark, default_fg, default_bg)
        }
    }
}

fn named_palette(
    c: NamedColor,
    is_dark: bool,
    default_fg: [u8; 3],
    default_bg: [u8; 3],
) -> [u8; 3] {
    if is_dark {
        match c {
            NamedColor::Foreground | NamedColor::BrightForeground => default_fg,
            NamedColor::Background => default_bg,
            NamedColor::Cursor => [235, 235, 235],
            NamedColor::Black | NamedColor::DimBlack => [38, 38, 38],
            NamedColor::Red | NamedColor::DimRed => [244, 104, 114],
            NamedColor::Green | NamedColor::DimGreen => [74, 222, 144],
            NamedColor::Yellow | NamedColor::DimYellow => [248, 198, 92],
            NamedColor::Blue | NamedColor::DimBlue => [110, 174, 248],
            NamedColor::Magenta | NamedColor::DimMagenta => [206, 142, 250],
            NamedColor::Cyan | NamedColor::DimCyan => [78, 218, 236],
            NamedColor::White | NamedColor::DimWhite => [224, 224, 224],
            NamedColor::BrightBlack => [138, 138, 138],
            NamedColor::BrightRed => [255, 132, 140],
            NamedColor::BrightGreen => [110, 242, 168],
            NamedColor::BrightYellow => [255, 218, 122],
            NamedColor::BrightBlue => [146, 198, 255],
            NamedColor::BrightMagenta => [224, 172, 255],
            NamedColor::BrightCyan => [120, 236, 250],
            NamedColor::BrightWhite => [250, 250, 250],
            NamedColor::DimForeground => [168, 168, 168],
        }
    } else {
        match c {
            NamedColor::Foreground | NamedColor::BrightForeground => default_fg,
            NamedColor::Background => default_bg,
            NamedColor::Cursor => [37, 99, 235],
            NamedColor::Black | NamedColor::DimBlack => [24, 32, 48],
            NamedColor::Red | NamedColor::DimRed => [202, 38, 52],
            NamedColor::Green | NamedColor::DimGreen => [22, 138, 74],
            NamedColor::Yellow | NamedColor::DimYellow => [176, 108, 12],
            NamedColor::Blue | NamedColor::DimBlue => [28, 98, 214],
            NamedColor::Magenta | NamedColor::DimMagenta => [146, 52, 204],
            NamedColor::Cyan | NamedColor::DimCyan => [14, 134, 158],
            NamedColor::White | NamedColor::DimWhite => [226, 232, 240],
            NamedColor::BrightBlack => [100, 116, 139],
            NamedColor::BrightRed => [225, 52, 66],
            NamedColor::BrightGreen => [28, 158, 86],
            NamedColor::BrightYellow => [196, 122, 16],
            NamedColor::BrightBlue => [37, 114, 235],
            NamedColor::BrightMagenta => [164, 68, 224],
            NamedColor::BrightCyan => [18, 152, 178],
            NamedColor::BrightWhite => [248, 250, 252],
            NamedColor::DimForeground => [82, 96, 117],
        }
    }
}

fn resolve_indexed_256(
    idx: u8,
    is_dark: bool,
    default_fg: [u8; 3],
    default_bg: [u8; 3],
) -> [u8; 3] {
    match idx {
        0 => named_palette(NamedColor::Black, is_dark, default_fg, default_bg),
        1 => named_palette(NamedColor::Red, is_dark, default_fg, default_bg),
        2 => named_palette(NamedColor::Green, is_dark, default_fg, default_bg),
        3 => named_palette(NamedColor::Yellow, is_dark, default_fg, default_bg),
        4 => named_palette(NamedColor::Blue, is_dark, default_fg, default_bg),
        5 => named_palette(NamedColor::Magenta, is_dark, default_fg, default_bg),
        6 => named_palette(NamedColor::Cyan, is_dark, default_fg, default_bg),
        7 => named_palette(NamedColor::White, is_dark, default_fg, default_bg),
        8 => named_palette(NamedColor::BrightBlack, is_dark, default_fg, default_bg),
        9 => named_palette(NamedColor::BrightRed, is_dark, default_fg, default_bg),
        10 => named_palette(NamedColor::BrightGreen, is_dark, default_fg, default_bg),
        11 => named_palette(NamedColor::BrightYellow, is_dark, default_fg, default_bg),
        12 => named_palette(NamedColor::BrightBlue, is_dark, default_fg, default_bg),
        13 => named_palette(NamedColor::BrightMagenta, is_dark, default_fg, default_bg),
        14 => named_palette(NamedColor::BrightCyan, is_dark, default_fg, default_bg),
        15 => named_palette(NamedColor::BrightWhite, is_dark, default_fg, default_bg),
        16..=231 => {
            let n = idx - 16;
            let r = n / 36;
            let g = (n % 36) / 6;
            let b = n % 6;
            let to_u8 = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            [to_u8(r), to_u8(g), to_u8(b)]
        }
        232..=255 => {
            let shade = 8 + (idx - 232) * 10;
            [shade, shade, shade]
        }
    }
}

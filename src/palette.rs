//! The quick panel: command palette (Cmd+Shift+P), Goto Anything (Cmd+P),
//! go to line (Ctrl+G), go to symbol (Cmd+R) and the theme/syntax pickers.
//!
//! In Goto Anything, `:42` jumps to a line, `@name` to a symbol and `#text`
//! to a match of the text (fuzzy, like the rest), either alone (current
//! file) or after a file query (in that file once it opens).

use crate::commands::Cmd;
use crate::files::FileIndex;
use crate::fuzzy;
use crate::symbols::{self, Symbol};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Key, Modifiers, Sense, Stroke, vec2};
use std::path::PathBuf;
use std::sync::Arc;

const MAX_ROWS: usize = 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Commands,
    Files,
    Theme,
    Syntax,
    /// A list the app supplies (e.g. Build With…); picking one sends `Event::Chose`.
    Choice,
}

/// What the app should do. `preview` events are undone by `Cancel`.
#[derive(Debug, PartialEq)]
pub enum Event {
    Run(Cmd),
    /// Run an editor command by name (see `editor_commands`).
    Editor(&'static str),
    /// A command added at run time (a plugin's), as a menu action name.
    Named(String),
    Open(PathBuf),
    /// 0-based line in the current file.
    GotoLine { line: usize, preview: bool },
    Theme { name: String, preview: bool },
    /// Select `cols` (chars) on 0-based `line` of the current file (`#term`).
    Select { line: usize, cols: std::ops::Range<usize>, preview: bool },
    /// In the file just opened, go to the symbol best matching this query
    /// (`file@name`); empty shows the symbol list.
    GotoSymbolNamed(String),
    /// In the file just opened, select the first match of this text (`file#term`).
    FindInFile(String),
    Syntax(String),
    Chose(usize),
    Cancel,
}

/// The current file's text, kept as a rope snapshot (a cheap clone) and
/// turned into a `String` only if a query needs it (`@symbol`, `#text`).
pub struct DocText {
    rope: ropey::Rope,
    text: std::cell::OnceCell<Arc<String>>,
}

impl DocText {
    pub fn new(rope: ropey::Rope) -> Self {
        Self { rope, text: std::cell::OnceCell::new() }
    }

    pub fn get(&self) -> Arc<String> {
        self.text
            .get_or_init(|| {
                let mut s = String::with_capacity(self.rope.len_bytes());
                self.rope.chunks().for_each(|c| s.push_str(c));
                Arc::new(s)
            })
            .clone()
    }

    /// Made into a string yet?
    #[cfg(test)]
    pub fn is_copied(&self) -> bool {
        self.text.get().is_some()
    }
}

/// Snapshot of the current file, taken when the panel opens.
pub struct Context {
    pub text: DocText,
    pub syntax: String,
    pub lines: usize,
    /// The window's folders (Goto Anything lists their files).
    pub roots: Vec<PathBuf>,
    pub theme: String,
    /// Open files, so Goto Anything finds them without a folder.
    pub open: Vec<PathBuf>,
    /// Recent files, which Goto Anything offers when no folder is open.
    pub recent: Vec<PathBuf>,
    /// A macro is being recorded: Record Macro reads Stop Recording Macro.
    pub recording_macro: bool,
}

struct Row {
    label: String,
    hits: Vec<usize>,
    /// Shown dimmed at the right (shortcut, symbol kind, `:line` suffix).
    detail: String,
    pick: Pick,
}

#[derive(Clone)]
enum Pick {
    Cmd(Cmd),
    Editor(&'static str),
    Named(String),
    File(PathBuf),
    Line(usize),
    /// A match on a line: (line, char columns).
    Span(usize, std::ops::Range<usize>),
    Theme(String),
    Syntax(String),
    Choice(usize),
}

pub struct Palette {
    pub open: bool,
    mode: Mode,
    text: String,
    selected: usize,
    focus: bool,
    ctx: Option<Context>,
    files: FileIndex,
    symbols: Option<Vec<Symbol>>,
    rows: Vec<Row>,
    /// (text, mode, files seen) the rows were built for.
    rows_key: Option<(String, Mode, usize)>,
    /// Row whose preview was last sent, so moving the selection previews once.
    previewed: Option<usize>,
    /// Items for `Mode::Choice`, and the field's placeholder.
    choices: Vec<String>,
    choice_hint: String,
    /// Editor commands as (id, palette name); shortcuts come from the keymap.
    editor_cmds: Vec<(&'static str, &'static str)>,
    /// Commands added at run time: (palette name, action name, shortcut).
    extra: Vec<(String, String, String)>,
}

impl Palette {
    pub fn new(editor_cmds: Vec<(&'static str, &'static str)>) -> Self {
        Self {
            open: false,
            mode: Mode::Commands,
            text: String::new(),
            selected: 0,
            focus: false,
            ctx: None,
            files: FileIndex::default(),
            symbols: None,
            rows: Vec::new(),
            rows_key: None,
            previewed: None,
            editor_cmds,
            extra: Vec::new(),
            choices: Vec::new(),
            choice_hint: String::new(),
        }
    }

    /// `prefix` seeds the query: ":" for go to line, "@" for symbols.
    pub fn show_mode(&mut self, mode: Mode, prefix: &str, ctx: Context, egui_ctx: &egui::Context) {
        if mode == Mode::Files {
            // Re-list the folder each time so new files show up; it streams in quickly.
            if ctx.roots.is_empty() {
                self.files = FileIndex::default();
            } else {
                self.files.start(&ctx.roots, Some(egui_ctx.clone()));
            }
        }
        self.open = true;
        self.mode = mode;
        self.text = prefix.to_owned();
        self.selected = 0;
        self.focus = true;
        self.symbols = None;
        self.rows_key = None;
        self.previewed = None;
        self.ctx = Some(ctx);
        if mode == Mode::Theme {
            // Start on the current theme.
            self.rebuild();
            let current = self.ctx.as_ref().map(|c| c.theme.clone()).unwrap_or_default();
            self.selected = self.rows.iter().position(|r| r.label == current).unwrap_or(0);
            self.previewed = Some(self.selected);
        }
    }

    /// Commands that come and go (plugins'), listed with the built-in ones.
    pub fn set_extra_commands(&mut self, extra: Vec<(String, String, String)>) {
        self.extra = extra;
    }

    /// Offer `choices` to pick from; the app gets `Event::Chose(index)`.
    pub fn show_choices(&mut self, hint: &str, choices: Vec<String>, ctx: Context, egui_ctx: &egui::Context) {
        self.choices = choices;
        self.choice_hint = hint.to_owned();
        self.show_mode(Mode::Choice, "", ctx, egui_ctx);
    }

    /// New labels for the choices on show, in the same order (a list shown
    /// at once and filled in when its details arrive). The highlighted
    /// choice stays highlighted. Ignored if another list is up by now.
    pub fn update_choices(&mut self, choices: Vec<String>) {
        if !self.open || self.mode != Mode::Choice || choices.len() != self.choices.len() {
            return;
        }
        let chosen = self.rows.get(self.selected).and_then(|r| if let Pick::Choice(i) = r.pick { Some(i) } else { None });
        self.choices = choices;
        self.rows_key = None;
        self.rebuild();
        if let Some(k) = chosen.and_then(|c| self.rows.iter().position(|r| matches!(r.pick, Pick::Choice(i) if i == c))) {
            self.selected = k;
        }
    }

    /// The choice labels on show (tests).
    #[cfg(test)]
    pub fn choice_labels(&self) -> &[String] {
        &self.choices
    }

    /// The highlighted row's label (tests).
    #[cfg(test)]
    pub fn selected_label(&self) -> Option<&str> {
        self.rows.get(self.selected).map(|r| r.label.as_str())
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn close(&mut self) {
        self.open = false;
        self.files.stop();
        self.ctx = None;
        self.symbols = None;
    }

    fn symbols(&mut self) -> &[Symbol] {
        let ctx = self.ctx.as_ref().expect("open palette has a context");
        self.symbols.get_or_insert_with(|| symbols::symbols(&ctx.syntax, &ctx.text.get()))
    }

    /// Recompute the rows when the query, mode or file list changed.
    fn rebuild(&mut self) {
        self.files.poll();
        let key = (self.text.clone(), self.mode, self.files.len());
        if self.rows_key.as_ref() == Some(&key) {
            return;
        }
        let first_build = self.rows_key.is_none();
        let kept = self.rows.get(self.selected).map(|r| r.label.clone());
        self.rows_key = Some(key);
        self.rows = match self.mode {
            Mode::Commands => self.command_rows(),
            Mode::Files => self.goto_rows(),
            Mode::Theme => {
                let names = crate::highlight::theme_names();
                let group = |n: &&str| crate::highlight::theme_group(n).map_or("", |g| g.label()).to_owned();
                rank_rows(&self.text, &names, |n| n, |n| Pick::Theme(n.to_string()), group)
            }
            Mode::Syntax => {
                let names = crate::highlight::syntax_names();
                rank_rows(&self.text, &names, |n| n, |n| Pick::Syntax(n.to_string()), |_| String::new())
            }
            Mode::Choice => {
                let items: Vec<(usize, &String)> = self.choices.iter().enumerate().collect();
                rank_rows(&self.text, &items, |c| c.1, |c| Pick::Choice(c.0), |_| String::new())
            }
        };
        // Streaming file results shouldn't yank the selection around.
        self.selected = if first_build { 0 } else { kept.and_then(|k| self.rows.iter().position(|r| r.label == k)).unwrap_or(0) };
    }

    /// A command's name in the list, which may say what it does right now.
    fn command_name(&self, c: Cmd) -> &'static str {
        match c {
            Cmd::RecordMacro if self.ctx.as_ref().is_some_and(|x| x.recording_macro) => "Tools: Stop Recording Macro",
            _ => c.name(),
        }
    }

    fn command_rows(&self) -> Vec<Row> {
        let mut items: Vec<(String, String, Pick)> = Cmd::ALL
            .iter()
            .filter(|c| **c != Cmd::CommandPalette)
            .map(|&c| (self.command_name(c).to_owned(), c.shortcut_label().unwrap_or_default(), Pick::Cmd(c)))
            .collect();
        let keymap = crate::keybindings::current();
        items.extend(self.editor_cmds.iter().map(|&(id, name)| (name.to_string(), keymap.label(crate::keybindings::Target::Editor(id)).unwrap_or_default(), Pick::Editor(id))));
        items.extend(self.extra.iter().map(|(name, act, key)| (name.clone(), key.clone(), Pick::Named(act.clone()))));
        items.extend(crate::highlight::syntax_names().into_iter().map(|s| (format!("Set Syntax: {s}"), String::new(), Pick::Syntax(s.to_owned()))));
        rank_rows(&self.text, &items, |i| &i.0, |i| i.2.clone(), |i| i.1.clone())
    }

    /// Goto Anything: `file`, `file:line`, `:line`, `@symbol`, `file@symbol`,
    /// `#text`, `file#text`.
    fn goto_rows(&mut self) -> Vec<Row> {
        let text = self.text.clone();
        let (file_q, rest) = match text.find([':', '@', '#']) {
            Some(i) => (&text[..i], Some(&text[i..])),
            None => (text.as_str(), None),
        };
        if file_q.is_empty() {
            match rest {
                Some(r) if r.starts_with(':') => {
                    let lines = self.ctx.as_ref().map_or(1, |c| c.lines);
                    return match r[1..].trim().parse::<usize>() {
                        Ok(n) if n >= 1 => {
                            let n = n.min(lines);
                            vec![Row { label: format!("Go to line {n}"), hits: vec![], detail: format!("of {lines}"), pick: Pick::Line(n - 1) }]
                        }
                        _ => vec![Row { label: format!("Type a line number between 1 and {lines}"), hits: vec![], detail: String::new(), pick: Pick::Line(usize::MAX) }],
                    };
                }
                Some(r) if r.starts_with('#') => {
                    let doc = self.ctx.as_ref().map(|c| c.text.get()).unwrap_or_default();
                    return text_matches(&doc, &r[1..], MAX_ROWS)
                        .into_iter()
                        .map(|m| Row { label: m.label, hits: m.hits, detail: format!(":{}", m.line + 1), pick: Pick::Span(m.line, m.cols) })
                        .collect();
                }
                Some(r) => {
                    let q = r[1..].to_owned();
                    let syms = self.symbols().to_vec();
                    return rank_rows(&q, &syms, |s| &s.name, |s| Pick::Line(s.line), |s| format!("{}  :{}", s.kind, s.line + 1));
                }
                None => {}
            }
        }
        // Files under the folders, plus open files outside them; with no
        // folder, recent files too.
        let roots = self.ctx.as_ref().map(|c| c.roots.clone()).unwrap_or_default();
        let mut paths: Vec<(String, PathBuf)> = self.files.entries().map(|(label, path)| (label.to_owned(), path)).collect();
        let recent = if roots.is_empty() { self.ctx.as_ref().map(|c| c.recent.clone()).unwrap_or_default() } else { Vec::new() };
        for p in self.ctx.as_ref().map(|c| c.open.clone()).unwrap_or_default().into_iter().chain(recent) {
            if !roots.iter().any(|r| p.starts_with(r)) && !paths.iter().any(|(_, q)| *q == p) {
                paths.push((p.display().to_string(), p));
            }
        }
        let mut rows = rank_rows(file_q, &paths, |p| &p.0, |p| Pick::File(p.1.clone()), |_| String::new());
        // Keep the `:line` / `@symbol` suffix: it applies after the file opens.
        for r in &mut rows {
            if let Some(suffix) = rest {
                r.detail = suffix.to_owned();
            }
        }
        rows
    }

    /// Draw the panel; returns what the app should do.
    pub fn show(&mut self, ctx: &egui::Context) -> Vec<Event> {
        let mut events = Vec::new();
        if !self.open {
            return events;
        }
        self.rebuild();
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let n = self.rows.len();
        if n > 0 {
            if up {
                self.selected = (self.selected + n - 1) % n;
            }
            if down {
                self.selected = (self.selected + 1) % n;
            }
        }
        let mut picked = enter.then_some(self.selected);

        let screen = ctx.content_rect();
        // Sizes follow the interface size (`ui_font_size`).
        let base = egui::TextStyle::Body.resolve(&ctx.global_style()).size;
        let width = (screen.width() - 32.0).min((base * 44.0).max(620.0));
        let visuals = ctx.global_style().visuals.clone();
        let fg = visuals.text_color();
        let accent = visuals.selection.bg_fill;
        let mut clicked_outside = false;
        // A click while the query field's context menu is open is that menu's.
        let menu_open = egui::Popup::is_any_open(ctx);
        let area = egui::Area::new(egui::Id::unique("palette"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(screen.center().x - width / 2.0, screen.top() + 44.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(8.0).corner_radius(8.0).show(ui, |ui| {
                    ui.set_width(width);
                    let hint = match self.mode {
                        Mode::Commands => "Type a command",
                        Mode::Files => "Go to file  ·  :line  ·  @symbol  ·  #text",
                        Mode::Theme => "Color scheme",
                        Mode::Syntax => "Syntax",
                        Mode::Choice => self.choice_hint.as_str(),
                    };
                    let id = egui::Id::unique("palette-query");
                    crate::fonts::ensure_cjk(ui.ctx(), &self.text);
                    let field = crate::ctxmenu::text_field(ui, id, &mut self.text, |ui, text| {
                        ui.add(egui::TextEdit::singleline(text).id(id).hint_text(hint).font(FontId::proportional((base + 2.0).max(16.0))).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)))
                    });
                    if std::mem::take(&mut self.focus) {
                        field.request_focus();
                    }
                    if !field.has_focus() && !self.focus {
                        field.request_focus();
                    }
                    if self.mode == Mode::Files && !self.files.is_ready() && self.ctx.as_ref().is_some_and(|c| !c.roots.is_empty()) {
                        ui.label(egui::RichText::new(format!("Indexing… {} files", self.files.len())).small().weak());
                    } else if self.mode == Mode::Files && self.files.is_truncated() {
                        ui.label(egui::RichText::new(format!("Only the first {} files are indexed", crate::files::FILE_LIMIT)).small().weak());
                    } else if self.mode == Mode::Files && self.ctx.as_ref().is_some_and(|c| c.roots.is_empty()) {
                        ui.label(egui::RichText::new("Open a folder to search its files").small().weak());
                    }
                    ui.add_space(4.0);
                    let row_h = (base + 14.0).max(26.0);
                    // The area lays out within last frame's size, so ask for
                    // this query's height outright: a list that had fewer
                    // rows would otherwise stay that short and scroll.
                    let max_h = row_h * 12.0;
                    let shown = self.rows.len().clamp(1, MAX_ROWS) as f32;
                    let list_h = (shown * (row_h + ui.spacing().item_spacing.y)).min(max_h);
                    egui::ScrollArea::vertical().max_height(max_h).min_scrolled_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                        for (i, row) in self.rows.iter().take(MAX_ROWS).enumerate() {
                            crate::fonts::ensure_cjk(ui.ctx(), &row.label);
                            crate::fonts::ensure_cjk(ui.ctx(), &row.detail);
                            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                            if i == self.selected {
                                ui.painter().rect_filled(rect, 4.0, accent);
                                if up || down {
                                    ui.scroll_to_rect(rect, None);
                                }
                            } else if resp.hovered() {
                                ui.painter().rect_filled(rect, 4.0, accent.gamma_multiply(0.4));
                            }
                            let galley = ui.painter().layout_job(highlighted(&row.label, &row.hits, base, fg, accent_text(&visuals)));
                            ui.painter().galley(egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0), galley, fg);
                            if !row.detail.is_empty() {
                                let job = crate::hidden::job(&row.detail, TextFormat::simple(FontId::proportional(crate::fonts::secondary_size(base)), visuals.weak_text_color()));
                                let g = ui.painter().layout_job(job);
                                ui.painter().galley(egui::pos2(rect.right() - 8.0 - g.size().x, rect.center().y - g.size().y / 2.0), g, visuals.weak_text_color());
                            }
                            if resp.clicked() {
                                picked = Some(i);
                            }
                        }
                        if self.rows.is_empty() {
                            ui.label(egui::RichText::new("No matches").weak());
                        }
                    });
                });
            });
        if ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() && !menu_open {
            clicked_outside = true;
        }

        if esc || clicked_outside {
            self.close();
            events.push(Event::Cancel);
            return events;
        }
        if let Some(i) = picked {
            if let Some(row) = self.rows.get(i).cloned_pick() {
                events.extend(self.finish(row));
            }
            return events;
        }
        // Live preview: jump to lines/symbols and try themes as you move.
        if self.previewed != Some(self.selected) {
            self.previewed = Some(self.selected);
            match self.rows.get(self.selected).map(|r| &r.pick) {
                Some(Pick::Line(l)) if *l != usize::MAX => events.push(Event::GotoLine { line: *l, preview: true }),
                Some(Pick::Span(line, cols)) => events.push(Event::Select { line: *line, cols: cols.clone(), preview: true }),
                Some(Pick::Theme(t)) => events.push(Event::Theme { name: t.clone(), preview: true }),
                _ => {}
            }
        }
        events
    }

    fn finish(&mut self, (pick, detail): (Pick, String)) -> Vec<Event> {
        let mut out = Vec::new();
        match pick {
            Pick::Line(usize::MAX) => return out, // no valid line typed yet
            Pick::Cmd(c) => out.push(Event::Run(c)),
            Pick::Editor(id) => out.push(Event::Editor(id)),
            Pick::Named(act) => out.push(Event::Named(act)),
            Pick::Line(l) => out.push(Event::GotoLine { line: l, preview: false }),
            Pick::Span(line, cols) => out.push(Event::Select { line, cols, preview: false }),
            Pick::Theme(t) => out.push(Event::Theme { name: t, preview: false }),
            Pick::Syntax(s) => out.push(Event::Syntax(s)),
            Pick::Choice(i) => out.push(Event::Chose(i)),
            Pick::File(p) => {
                out.push(Event::Open(p));
                // Once the file is open: "file:42" → line 42, "file@x" → the
                // symbol best matching x (the symbol list for a bare "@"),
                // "file#x" → the first match of x.
                if let Some(n) = detail.strip_prefix(':').and_then(|n| n.trim().parse::<usize>().ok()) {
                    out.push(Event::GotoLine { line: n.saturating_sub(1), preview: false });
                } else if let Some(q) = detail.strip_prefix('@') {
                    out.push(Event::GotoSymbolNamed(q.trim().to_owned()));
                } else if let Some(q) = detail.strip_prefix('#').filter(|q| !q.trim().is_empty()) {
                    out.push(Event::FindInFile(q.trim().to_owned()));
                }
            }
        }
        self.close();
        out
    }
}

trait ClonedPick {
    fn cloned_pick(self) -> Option<(Pick, String)>;
}

impl ClonedPick for Option<&Row> {
    fn cloned_pick(self) -> Option<(Pick, String)> {
        self.map(|r| (r.pick.clone(), r.detail.clone()))
    }
}

/// A line of the file matching a `#` search.
pub struct TextMatch {
    /// 0-based line, and the match on it in chars.
    pub line: usize,
    pub cols: std::ops::Range<usize>,
    /// The line as shown (leading whitespace dropped, shortened) and the
    /// matched chars in it.
    label: String,
    hits: Vec<usize>,
}

/// Longest line label shown for a `#` match.
const LINE_LABEL_CHARS: usize = 200;

/// Lines of `text` matching `term`, at most `limit`: the lines containing
/// it (ignoring case) in file order, or if there are none, the best fuzzy
/// matches (its letters in order), best first.
pub fn text_matches(text: &str, term: &str, limit: usize) -> Vec<TextMatch> {
    let term = term.trim();
    if term.is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let label_of = |line: &str| -> (usize, String) {
        let body = line.trim_start();
        let skip = line.chars().count() - body.chars().count();
        (skip, body.chars().take(LINE_LABEL_CHARS).collect())
    };
    let mut out = Vec::new();
    if let Ok(re) = regex::RegexBuilder::new(&regex::escape(term)).case_insensitive(true).build() {
        for (n, line) in lines.iter().enumerate() {
            let Some(m) = re.find(line) else { continue };
            let start = line[..m.start()].chars().count();
            let cols = start..start + m.as_str().chars().count();
            let (skip, label) = label_of(line);
            let hits = cols.clone().map(|c| c - skip.min(c)).filter(|&c| c < LINE_LABEL_CHARS).collect();
            out.push(TextMatch { line: n, cols, label, hits });
            if out.len() >= limit {
                break;
            }
        }
    }
    if !out.is_empty() {
        return out;
    }
    let labels: Vec<(usize, String)> = lines.iter().map(|l| label_of(l)).collect();
    fuzzy::rank(term, &labels, |l| &l.1, limit)
        .into_iter()
        .map(|(n, _, hits)| {
            let skip = labels[n].0;
            let cols = hits.first().map_or(0..0, |&a| a + skip..hits.last().map_or(a, |&b| b) + skip + 1);
            TextMatch { line: n, cols, label: labels[n].1.clone(), hits }
        })
        .collect()
}

fn accent_text(v: &egui::Visuals) -> Color32 {
    if v.dark_mode { Color32::from_rgb(0x5e, 0xea, 0xd4) } else { Color32::from_rgb(0x0e, 0x74, 0x90) }
}

fn rank_rows<T>(
    query: &str,
    items: &[T],
    key: impl Fn(&T) -> &str,
    pick: impl Fn(&T) -> Pick,
    detail: impl Fn(&T) -> String,
) -> Vec<Row> {
    fuzzy::rank(query.trim(), items, &key, MAX_ROWS)
        .into_iter()
        .map(|(i, _, hits)| Row { label: key(&items[i]).to_owned(), hits, detail: detail(&items[i]), pick: pick(&items[i]) })
        .collect()
}

/// The label with matched chars bold and tinted.
/// The text a row named `label` is laid out as (tests of other modules' rows).
#[cfg(all(test, unix))]
pub fn highlighted_for_tests(label: &str) -> String {
    highlighted(label, &[], 14.0, Color32::WHITE, Color32::RED).text
}

fn highlighted(label: &str, hits: &[usize], size: f32, fg: Color32, accent: Color32) -> LayoutJob {
    let font = FontId::proportional(size);
    let normal = TextFormat::simple(font.clone(), fg);
    let mut hit = TextFormat::simple(font, accent);
    hit.underline = Stroke::new(1.0, accent.gamma_multiply(0.5));
    let mut job = LayoutJob::default();
    let mut buf = String::new();
    let mut in_hit = false;
    for (i, c) in label.chars().enumerate() {
        let h = hits.binary_search(&i).is_ok();
        if h != in_hit && !buf.is_empty() {
            crate::hidden::append(&mut job, &std::mem::take(&mut buf), 0.0, if in_hit { hit.clone() } else { normal.clone() });
        }
        in_hit = h;
        buf.push(c);
    }
    // File, symbol and choice names can hold hidden characters: markers, never raw.
    crate::hidden::append(&mut job, &buf, 0.0, if in_hit { hit } else { normal });
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_mark_hidden_characters_and_keep_match_highlights() {
        let job = highlighted("evil\u{202E}gnp.rs", &[0, 1, 6], 14.0, Color32::WHITE, Color32::RED);
        assert_eq!(crate::hidden::shown(&job), "evil\u{2009}RLO\u{2009}gnp.rs");
        let red: String = job.sections.iter().filter(|s| s.format.color == Color32::RED).map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0]).collect();
        assert_eq!(red, "evn", "matched chars stay highlighted");
    }

    fn ctx(text: &str, syntax: &str) -> Context {
        Context {
            text: DocText::new(ropey::Rope::from_str(text)),
            syntax: syntax.into(),
            lines: text.lines().count().max(1),
            roots: Vec::new(),
            theme: crate::highlight::DEFAULT_THEME.into(),
            open: vec![PathBuf::from("/tmp/x/main.rs"), PathBuf::from("/tmp/x/notes.md")],
            recent: Vec::new(),
            recording_macro: false,
        }
    }

    fn palette(mode: Mode, prefix: &str, c: Context) -> Palette {
        let mut p = Palette::new(vec![("duplicate", "Edit: Duplicate Line")]);
        p.show_mode(mode, prefix, c, &egui::Context::default());
        p.rebuild();
        p
    }

    #[test]
    fn commands_include_app_editor_and_syntax_entries() {
        let mut p = palette(Mode::Commands, "", ctx("", "Plain Text"));
        p.text = "dupl".into();
        p.rebuild();
        assert_eq!(p.rows[0].label, "Edit: Duplicate Line");
        p.text = "save all".into();
        p.rebuild();
        assert_eq!(p.rows[0].label, "File: Save All");
        p.text = "set syntax rust".into();
        p.rebuild();
        assert!(p.rows[0].label.starts_with("Set Syntax: Rust"));
    }

    /// The list is as tall as its rows (up to its limit) every frame, also
    /// after a query with fewer results: it never keeps an earlier height.
    #[test]
    fn list_height_follows_the_results() {
        let ectx = egui::Context::default();
        let mut p = Palette::new(vec![]);
        p.show_mode(Mode::Commands, "", ctx("", "Plain Text"), &ectx);
        let height = |p: &mut Palette, query: &str| {
            p.text = query.into();
            for _ in 0..3 {
                let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 800.0))), ..Default::default() };
                ectx.run_ui(raw, |ui| {
                    p.show(ui.ctx());
                })
                .textures_delta
                .clear();
            }
            (p.rows.len(), ectx.memory(|m| m.area_rect(egui::Id::unique("palette"))).unwrap().height())
        };
        // Rows as the panel draws them, with spacing between; the list is at
        // most twelve rows tall (and scrolls past that).
        let style = ectx.global_style();
        let row = (style.text_styles[&egui::TextStyle::Body].size + 14.0).max(26.0);
        let shown = |n: usize| (n as f32 * (row + style.spacing.item_spacing.y) - style.spacing.item_spacing.y).min(row * 12.0);
        let (n_few, few) = height(&mut p, "documentation");
        for query in ["split", "help", "", "wrap"] {
            let (n, h) = height(&mut p, query);
            assert!((h - few - (shown(n) - shown(n_few))).abs() < 0.5, "{query:?}: {h} for {n} rows, {few} for {n_few}");
        }
        assert_eq!(height(&mut p, "documentation").1, few, "and back down");
    }

    /// Words typed in the order the command names them beat the same words
    /// found apart ("rename note" is Rename Note, not Notes … Rename).
    #[test]
    fn words_in_order_rank_first() {
        let mut p = palette(Mode::Commands, "", ctx("", "Plain Text"));
        for (query, best) in [
            ("rename note", "Notes: Rename Note…"),
            ("undo rename", "Notes: Undo Rename"),
            ("new terminal", "Terminal: New Terminal"),
            ("new note", "Notes: New Note…"),
            ("find tag", "Notes: Find Tag…"),
            ("save all", "File: Save All"),
        ] {
            p.text = query.into();
            p.rebuild();
            assert_eq!(p.rows[0].label, best, "{query}");
        }
    }

    #[test]
    fn shortcut_column_follows_the_keymap() {
        use crate::keybindings::{Keymap, install};
        let (k, _) = Keymap::with_user(r#"[ { "keys": ["ctrl+alt+shift+d"], "command": "duplicate_line" }, { "keys": ["primary+k", "primary+s"], "command": "save_all" } ]"#).unwrap();
        install(k);
        let mut p = palette(Mode::Commands, "", ctx("", "Plain Text"));
        p.text = "dupl".into();
        p.rebuild();
        let mods = Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT;
        assert_eq!(p.rows[0].detail, crate::keys::label(mods, Key::D));
        p.text = "save all".into();
        p.rebuild();
        assert_eq!(p.rows[0].detail, format!("{} {}", crate::keys::label(Modifiers::COMMAND, Key::K), crate::keys::label(Modifiers::COMMAND, Key::S)));
        install(Keymap::defaults());
    }

    #[test]
    fn goto_line_and_symbol_queries() {
        let text = "fn alpha() {}\nstruct Beta;\nfn gamma() {}\n";
        let mut p = palette(Mode::Files, ":2", ctx(text, "Rust"));
        assert!(matches!(p.rows[0].pick, Pick::Line(1)));
        p.text = ":99".into();
        p.rebuild();
        assert!(matches!(p.rows[0].pick, Pick::Line(2)), "clamped to the last line");
        p.text = "@gam".into();
        p.rebuild();
        assert_eq!(p.rows[0].label, "gamma");
        assert!(matches!(p.rows[0].pick, Pick::Line(2)));
    }

    #[test]
    fn files_without_a_folder_come_from_open_tabs_and_keep_line_suffix() {
        let mut p = palette(Mode::Files, "", ctx("", "Plain Text"));
        p.text = "main:12".into();
        p.rebuild();
        assert!(p.rows[0].label.ends_with("main.rs"));
        let events = p.finish(p.rows.first().cloned_pick().unwrap());
        assert_eq!(events, vec![Event::Open("/tmp/x/main.rs".into()), Event::GotoLine { line: 11, preview: false }]);
        assert!(!p.open);
    }

    #[test]
    fn file_then_symbol_keeps_the_symbol() {
        let mut p = palette(Mode::Files, "", ctx("", "Plain Text"));
        p.text = "main@helper".into();
        p.rebuild();
        assert!(p.rows[0].label.ends_with("main.rs"));
        let events = p.finish(p.rows.first().cloned_pick().unwrap());
        assert_eq!(events, vec![Event::Open("/tmp/x/main.rs".into()), Event::GotoSymbolNamed("helper".into())]);
        // A bare "@" after the file still opens the symbol list there.
        let mut p = palette(Mode::Files, "main@", ctx("", "Plain Text"));
        let events = p.finish(p.rows.first().cloned_pick().unwrap());
        assert_eq!(events, vec![Event::Open("/tmp/x/main.rs".into()), Event::GotoSymbolNamed(String::new())]);
    }

    #[test]
    fn the_file_text_is_copied_only_for_symbol_and_text_queries() {
        let copied = |p: &Palette| p.ctx.as_ref().unwrap().text.is_copied();
        let mut p = palette(Mode::Commands, "", ctx("fn alpha() {}\n", "Rust"));
        p.text = "save".into();
        p.rebuild();
        assert!(!copied(&p), "the command palette never reads the file");
        let mut p = palette(Mode::Files, "main", ctx("fn alpha() {}\n", "Rust"));
        p.text = ":1".into();
        p.rebuild();
        assert!(!copied(&p), "nor do file names and line numbers");
        p.text = "@alp".into();
        p.rebuild();
        assert!(copied(&p));
        assert_eq!(p.rows[0].label, "alpha");
    }

    #[test]
    fn hash_searches_inside_the_file() {
        let text = "fn alpha() {}\nlet beta_value = 2;\nfn gamma() { Beta::new() }\n";
        let mut p = palette(Mode::Files, "#beta", ctx(text, "Rust"));
        assert_eq!(p.rows.len(), 2, "each line with a match");
        assert!(p.rows[0].label.contains("beta_value"));
        let events = p.finish(p.rows.first().cloned_pick().unwrap());
        assert_eq!(events, vec![Event::Select { line: 1, cols: 4..8, preview: false }]);
        // Fuzzy: the letters in order, like the rest of Goto Anything.
        let p = palette(Mode::Files, "#bvl", ctx(text, "Rust"));
        assert_eq!(p.rows.len(), 1);
        assert!(matches!(p.rows[0].pick, Pick::Span(1, _)));
        // After a file query, the search runs once the file is open.
        let mut p = palette(Mode::Files, "notes#todo", ctx(text, "Rust"));
        let events = p.finish(p.rows.first().cloned_pick().unwrap());
        assert_eq!(events, vec![Event::Open("/tmp/x/notes.md".into()), Event::FindInFile("todo".into())]);
    }
}

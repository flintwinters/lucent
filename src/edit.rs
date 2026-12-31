use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use tui_textarea::{CursorMove as Move, TextArea};

fn jump(editor: &mut TextArea, (row, col): (usize, usize)) {
    editor.cancel_selection();
    let r = u16::try_from(row).unwrap_or(u16::MAX);
    let c = u16::try_from(col).unwrap_or(u16::MAX);
    editor.move_cursor(Move::Jump(r, 0));
    for _ in usize::from(r)..row {
        editor.move_cursor(Move::Down)
    }
    if row == usize::from(r) {
        editor.move_cursor(Move::Jump(r, c))
    }
    for _ in editor.cursor().1..col {
        editor.move_cursor(Move::Forward)
    }
}

struct Command {
    cursor: (usize, usize),
    steps: usize,
}

#[derive(Default)]
struct History {
    undo: std::collections::VecDeque<Command>,
    redo: Vec<Command>,
}

impl History {
    fn record(
        &mut self,
        editor: &mut TextArea,
        replace: bool,
        edit: impl FnOnce(&mut TextArea) -> bool,
    ) {
        let cursor = editor.cursor();
        let removed = replace && selected(editor) && editor.cut();
        let steps = usize::from(removed) + usize::from(edit(editor));
        if steps == 0 {
            return;
        }
        let retained: usize = self.undo.iter().chain(&self.redo).map(|c| c.steps).sum();
        if !self.redo.is_empty() && retained == editor.max_histories() {
            self.undo.pop_front();
        }
        self.redo.clear();
        self.undo.push_back(Command { cursor, steps });
        let mut used: usize = self.undo.iter().map(|cmd| cmd.steps).sum();
        while used > editor.max_histories() {
            used -= self.undo.pop_front().unwrap().steps;
        }
    }

    fn undo(&mut self, editor: &mut TextArea) {
        if let Some(command) = self.undo.pop_back() {
            for _ in 0..command.steps {
                assert!(editor.undo());
            }
            jump(editor, command.cursor);
            self.redo.push(command);
        }
    }

    fn redo(&mut self, editor: &mut TextArea) {
        if let Some(command) = self.redo.pop() {
            for _ in 0..command.steps {
                assert!(editor.redo());
            }
            self.undo.push_back(command);
        }
    }
}

enum Clipboard {
    Text(String),
    Line(String),
}

fn selected(editor: &TextArea) -> bool {
    editor.selection_range().is_some_and(|(a, b)| a != b)
}

impl Clipboard {
    fn capture(editor: &mut TextArea, key: char) -> (Self, bool) {
        if key != 'k' && selected(editor) {
            let changed = if key == 'c' {
                editor.copy();
                false
            } else {
                editor.cut()
            };
            return (Self::Text(editor.yank_text()), changed);
        }
        let row = editor.cursor().0;
        let line = editor.lines()[row].clone();
        if key == 'c' || editor.is_empty() {
            return (Self::Line(line), false);
        }
        editor.cancel_selection();
        if row + 1 == editor.lines().len() {
            editor.move_cursor(Move::End);
            editor.start_selection();
            editor.move_cursor(Move::Head);
            editor.move_cursor(Move::Back);
        } else {
            editor.move_cursor(Move::Head);
            editor.start_selection();
            editor.move_cursor(Move::Down);
        }
        (Self::Line(line), editor.cut())
    }

    fn paste(&self, editor: &mut TextArea, replace_selection: bool) -> bool {
        match self {
            Self::Line(line) if !replace_selection && !editor.is_empty() => {
                let (row, col) = editor.cursor();
                if col > 0 && col == editor.lines()[row].chars().count() {
                    editor.insert_str(format!("\n{line}"))
                } else {
                    editor.move_cursor(Move::Head);
                    editor.insert_str(format!("{line}\n"))
                }
            }
            Self::Line(text) | Self::Text(text) => editor.insert_str(text),
        }
    }
}

#[derive(Default)]
pub struct Editing {
    pub view: crate::markdown::View,
    clipboard: Option<Clipboard>,
    history: History,
    search: String,
    pub find: Option<String>,
}

impl Editing {
    pub fn close_document(&mut self) {
        self.history = History::default();
        self.view = Default::default();
        self.clear_search();
    }
    pub fn paste(&mut self, editor: &mut TextArea, text: &str) {
        self.history.record(editor, true, |e| e.insert_str(text));
    }
    fn clear_search(&mut self) {
        self.search.clear();
        self.find = None;
    }
    pub fn prompt(&mut self, editor: &mut TextArea, key: KeyEvent) -> String {
        let query = self.find.as_mut().unwrap();
        match key.code {
            K::Esc => self.find = None,
            K::Enter => {
                self.search = self.find.take().unwrap();
                if !self.search.is_empty() && !self.locate(editor, false, true) {
                    return " No matches".into();
                }
            }
            K::Backspace => {
                query.pop();
            }
            K::Char(c) if !key.modifiers.intersects(M::CONTROL | M::ALT) => query.push(c),
            _ => {}
        }
        String::new()
    }

    fn locate(&self, editor: &mut TextArea, back: bool, include_current: bool) -> bool {
        if self.search.is_empty() {
            return false;
        }
        let origin = editor.selection_range().map_or(editor.cursor(), |(a, _)| a);
        let here = (
            origin.0,
            editor.lines()[origin.0]
                .char_indices()
                .nth(origin.1)
                .map_or(editor.lines()[origin.0].len(), |(i, _)| i),
        );
        let mut wrap = None;
        let mut found = None;
        'rows: for (row, line) in editor.lines().iter().enumerate() {
            for (byte, _) in line.match_indices(&self.search) {
                let pos = (row, byte);

                if back {
                    wrap = Some(pos);
                    if pos < here {
                        found = Some(pos)
                    }
                } else {
                    wrap.get_or_insert(pos);
                    if pos > here || include_current && pos == here {
                        found = Some(pos);
                        break 'rows;
                    }
                }
            }
        }
        let Some((row, byte)) = found.or(wrap) else {
            return false;
        };
        let col = editor.lines()[row][..byte].chars().count();
        jump(editor, (row, col));
        editor.start_selection();
        for _ in self.search.chars() {
            editor.move_cursor(Move::Forward)
        }
        true
    }

    pub fn input(&mut self, editor: &mut TextArea, key: KeyEvent) {
        let ctrl = key.modifiers.contains(M::CONTROL);
        let shift = key.modifiers.contains(M::SHIFT);
        match (ctrl, key.code) {
            (true, K::Char('f')) => self.find = Some(String::new()),
            (true, K::Char('n' | 'p')) => {
                self.locate(editor, key.code == K::Char('p'), false);
            }
            (_, K::Esc) => {
                editor.cancel_selection();
                self.clear_search();
            }
            (true, K::Char('a')) => editor.select_all(),
            (true, K::Char('v')) => {
                if let Some(clipboard) = &self.clipboard {
                    let replace = selected(editor);
                    self.history
                        .record(editor, true, |e| clipboard.paste(e, replace));
                }
            }
            (true, K::Char(key @ ('c' | 'x' | 'k'))) => {
                self.history.record(editor, false, |e| {
                    let (content, cut) = Clipboard::capture(e, key);
                    self.clipboard = Some(content);
                    cut
                });
            }
            (true, K::Char('d')) => self.history.record(editor, false, |editor| {
                editor.cancel_selection();
                let line = format!("\n{}", editor.lines()[editor.cursor().0]);
                editor.move_cursor(Move::End);
                editor.insert_str(line)
            }),
            (true, K::Home | K::End | K::Up | K::Down) | (_, K::PageUp | K::PageDown) => {
                if !shift {
                    editor.cancel_selection()
                } else if editor.selection_range().is_none() {
                    editor.start_selection()
                }
                if matches!(key.code, K::PageUp | K::PageDown) {
                    let direction = if key.code == K::PageUp {
                        Move::Up
                    } else {
                        Move::Down
                    };
                    for _ in 0..self.view.height.max(1) {
                        editor.move_cursor(direction);
                    }
                    return;
                }
                let top = matches!(key.code, K::Home | K::Up);
                editor.move_cursor(if top { Move::Top } else { Move::Bottom });
                editor.move_cursor(if top { Move::Head } else { Move::End });
            }
            (true, K::Right) => {
                let (row, col) = editor.cursor();
                editor.input(key);
                if editor.cursor() == (row + 1, 0) && col < editor.lines()[row].chars().count() {
                    editor.move_cursor(Move::Back);
                }
            }
            (true, K::Backspace) => {
                self.history.record(editor, false, |e| e.delete_word());
            }
            (true, K::Delete) => {
                self.history.record(editor, false, |e| e.delete_next_word());
            }
            (true, K::Char('z')) if !shift => {
                self.history.undo(editor);
            }
            (true, K::Char('y' | 'z' | 'Z')) => {
                self.history.redo(editor);
            }
            (_, K::Left | K::Right | K::Up | K::Down | K::Home | K::End) => {
                editor.input(key);
            }
            (false, _) => {
                let insert = matches!(key.code, K::Enter | K::Tab | K::Char(_))
                    && !key.modifiers.contains(M::ALT);
                self.history
                    .record(editor, insert, |e| e.input_without_shortcuts(key));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(K::Char(c), M::CONTROL)
    }

    #[test]
    fn word_right_stops_before_the_newline() {
        let mut editor = TextArea::new(vec!["one café".into(), "next".into()]);
        let mut editing = Editing::default();
        let right = KeyEvent::new(K::Right, M::CONTROL);
        editing.input(&mut editor, right);
        assert_eq!(editor.cursor(), (0, 4));
        editing.input(&mut editor, right);
        assert_eq!(editor.cursor(), (0, 8));
        editing.input(&mut editor, right);
        assert_eq!(editor.cursor(), (1, 0));
        editor.move_cursor(Move::Jump(0, 5));
        editing.input(&mut editor, KeyEvent::new(K::Right, M::CONTROL | M::SHIFT));
        assert_eq!(editor.selection_range(), Some(((0, 5), (0, 8))));
    }

    #[test]
    fn selection_clipboard_and_line_edits() {
        let mut editor = TextArea::new(vec!["λ".into(), "two".into()]);
        let mut editing = Editing::default();
        editing.input(&mut editor, KeyEvent::new(K::Right, M::SHIFT));
        editing.input(&mut editor, ctrl('c'));
        editing.input(&mut editor, ctrl('d'));
        assert_eq!(editor.lines(), ["λ", "λ", "two"]);
        editing.input(&mut editor, ctrl('v'));
        assert_eq!(editor.lines(), ["λ", "λλ", "two"]);
        editing.input(&mut editor, ctrl('k'));
        assert_eq!(editor.lines(), ["λ", "two"]);
        editing.input(&mut editor, ctrl('a'));
        editing.input(&mut editor, ctrl('x'));
        assert_eq!(editor.lines(), [""]);
        editing.input(&mut editor, ctrl('v'));
        assert_eq!(editor.lines(), ["λ", "two"]);
    }

    #[test]
    fn find_wraps_and_treats_punctuation_literally() {
        let mut editor = TextArea::new(vec!["λ.".into(), "word.".into()]);
        let mut editing = Editing::default();
        editing.input(&mut editor, ctrl('f'));
        editing.prompt(&mut editor, KeyEvent::new(K::Char('.'), M::NONE));
        editing.prompt(&mut editor, KeyEvent::new(K::Enter, M::NONE));
        assert_eq!(editor.selection_range(), Some(((0, 1), (0, 2))));
        editing.input(&mut editor, ctrl('p'));
        assert_eq!(editor.selection_range(), Some(((1, 4), (1, 5))));
        editing.input(&mut editor, ctrl('n'));
        assert_eq!(editor.selection_range(), Some(((0, 1), (0, 2))));
    }

    #[test]
    fn clipboard_without_selection_keeps_lines_intact() {
        let mut editing = Editing::default();
        let mut editor = TextArea::new(vec!["café".into()]);
        editor.move_cursor(Move::Jump(0, 2));
        editing.input(&mut editor, ctrl('c'));
        assert_eq!(editor.cursor(), (0, 2));
        editing.input(&mut editor, ctrl('v'));
        assert_eq!(editor.lines(), ["café", "café"]);
        editing.input(&mut editor, ctrl('z'));
        assert_eq!(editor.lines(), ["café"]);
        editing.input(&mut editor, ctrl('x'));
        assert!(editor.is_empty());
        editing.input(&mut editor, ctrl('v'));
        assert_eq!(editor.lines(), ["café"]);
    }

    #[test]
    fn undo_restores_command_start_even_after_navigation() {
        for key in ['x', 'k', 'd', 'v'] {
            for row in 0..3 {
                let mut editing = Editing::default();
                let original = ["αβγ", "middle", "last"];
                let mut editor = TextArea::new(original.map(String::from).to_vec());
                editor.move_cursor(Move::Jump(row, 2));
                editing.input(&mut editor, ctrl('c'));
                editing.input(&mut editor, ctrl(key));
                let after = editor.cursor();
                editor.move_cursor(Move::Top);
                editing.input(&mut editor, ctrl('z'));
                assert_eq!(editor.lines(), original);
                assert_eq!(editor.cursor(), (row as usize, 2), "Ctrl+{key}");
                editing.input(&mut editor, ctrl('y'));
                assert_eq!(editor.cursor(), after);
            }
        }
    }

    #[test]
    fn replacement_and_forward_delete_restore_the_active_endpoint() {
        let mut editor = TextArea::new(vec!["abcd".into()]);
        let mut editing = Editing::default();
        editor.move_cursor(Move::Jump(0, 3));
        editor.start_selection();
        editor.move_cursor(Move::Back);
        editing.paste(&mut editor, "λ\nβ");
        assert_eq!(editor.lines(), ["abλ", "βd"]);
        editing.input(&mut editor, ctrl('z'));
        assert_eq!(editor.lines(), ["abcd"]);
        assert_eq!(editor.cursor(), (0, 2));
        editing.input(&mut editor, KeyEvent::new(K::Delete, M::NONE));
        editing.input(&mut editor, ctrl('y'));
        assert_eq!(editor.lines(), ["abd"]);
        editing.input(&mut editor, ctrl('z'));
        assert_eq!(editor.lines(), ["abcd"]);
        assert_eq!(editor.cursor(), (0, 2));
    }

    #[test]
    fn branching_at_the_history_limit_keeps_complete_commands() {
        let mut editor = TextArea::default();
        editor.set_max_histories(4);
        let mut editing = Editing::default();
        for ch in "abcd".chars() {
            editing.input(&mut editor, KeyEvent::new(K::Char(ch), M::NONE));
        }
        for _ in 0..2 {
            editing.input(&mut editor, ctrl('z'));
        }
        editing.paste(&mut editor, "X");
        for _ in 0..4 {
            editing.input(&mut editor, ctrl('z'));
        }
        assert_eq!(editor.lines(), ["a"]);
        assert_eq!(editor.cursor(), (0, 1));
        for _ in 0..4 {
            editing.input(&mut editor, ctrl('y'));
        }
        assert_eq!(editor.lines(), ["abX"]);
    }

    #[test]
    fn cut_and_restore_each_line() {
        for row in 0..3 {
            let mut editing = Editing::default();
            let mut editor = TextArea::new(vec!["first".into(), "middle".into(), "last".into()]);
            editor.move_cursor(Move::Jump(row, 1));
            editing.input(&mut editor, ctrl('x'));
            assert_eq!(editor.lines().len(), 2);
            editing.input(&mut editor, ctrl('v'));
            assert_eq!(editor.lines(), ["first", "middle", "last"]);
        }
    }
}

use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use tui_textarea::{CursorMove as Move, TextArea};

enum Clipboard {
    Text(String),
    Line(String),
}

fn selected(editor: &TextArea) -> bool {
    editor.selection_range().is_some_and(|(a, b)| a != b)
}

impl Clipboard {
    fn capture(editor: &mut TextArea, key: char) -> Self {
        if key != 'k' && selected(editor) {
            if key == 'c' {
                editor.copy()
            } else {
                editor.cut();
            }
            return Self::Text(editor.yank_text());
        }
        let row = editor.cursor().0;
        let line = editor.lines()[row].clone();
        if key != 'c' && !editor.is_empty() {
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
            editor.cut();
        }
        Self::Line(line)
    }

    fn paste(&self, editor: &mut TextArea) {
        match self {
            Self::Line(line) if !selected(editor) && !editor.is_empty() => {
                let (row, col) = editor.cursor();
                if col > 0 && col == editor.lines()[row].chars().count() {
                    editor.insert_str(format!("\n{line}"));
                } else {
                    editor.move_cursor(Move::Head);
                    editor.insert_str(format!("{line}\n"));
                }
            }
            Self::Line(text) | Self::Text(text) => {
                editor.insert_str(text);
            }
        }
    }
}

#[derive(Default)]
pub struct Editing {
    pub view: crate::markdown::View,
    clipboard: Option<Clipboard>,
    search: String,
    pub find: Option<String>,
}

impl Editing {
    pub fn clear_search(&mut self) {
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
                    clipboard.paste(editor);
                }
            }
            (true, K::Char(key @ ('c' | 'x' | 'k'))) => {
                self.clipboard = Some(Clipboard::capture(editor, key));
            }
            (true, K::Char('d')) => {
                editor.cancel_selection();
                let line = format!("\n{}", editor.lines()[editor.cursor().0]);
                editor.move_cursor(Move::End);
                editor.insert_str(line);
            }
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
                editor.delete_word();
            }
            (true, K::Delete) => {
                editor.delete_next_word();
            }
            (true, K::Char('z')) if !shift => {
                editor.undo();
            }
            (true, K::Char('y' | 'z' | 'Z')) => {
                editor.redo();
            }
            (_, K::Left | K::Right | K::Up | K::Down | K::Home | K::End) => {
                editor.input(key);
            }
            (false, _) => {
                editor.input_without_shortcuts(key);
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

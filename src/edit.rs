use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use tui_textarea::{CursorMove as Move, TextArea};

#[derive(Default)]
pub struct Editing {
    pub view: crate::markdown::View,
    clipboard: String,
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
                if !self.clipboard.is_empty() {
                    editor.insert_str(&self.clipboard);
                }
            }
            (true, K::Char('c' | 'x' | 'k')) => {
                if key.code == K::Char('k') {
                    editor.cancel_selection();
                    editor.move_cursor(Move::Head);
                    editor.start_selection();
                    editor.move_cursor(Move::End);
                    editor.move_cursor(Move::Forward);
                }
                if editor.selection_range().is_some_and(|(a, b)| a != b) {
                    if key.code == K::Char('c') {
                        editor.copy()
                    } else {
                        editor.cut();
                    }
                    self.clipboard = editor.yank_text();
                }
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
}

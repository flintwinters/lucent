use pulldown_cmark::{Event, Options, Parser, Tag};
use ratatui::prelude::*;
use std::ops::Range;
use tui_textarea::TextArea;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub struct View {
    top: usize,
    left: usize,
    pub height: usize,
    source: String,
    tokens: Vec<(Range<usize>, Style)>,
}

fn highlight(source: &str) -> Vec<(Range<usize>, Style)> {
    let options =
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
    Parser::new_ext(source, options)
        .into_offset_iter()
        .filter_map(|(event, mut range)| {
            let base = Style::default();
            let style = match event {
                Event::Start(Tag::Heading { .. }) => base.cyan().bold(),
                Event::Start(Tag::BlockQuote(_)) => base.green().italic(),
                Event::Start(Tag::CodeBlock(_)) | Event::Code(_) => base.yellow(),
                Event::Start(Tag::Strong) => base.magenta().bold(),
                Event::Start(Tag::Emphasis) => base.magenta().italic(),
                Event::Start(Tag::Strikethrough) => base.crossed_out(),
                Event::Start(Tag::Link { .. } | Tag::Image { .. }) => {
                    base.light_blue().underlined()
                }
                Event::Start(Tag::TableHead) => base.cyan().bold(),
                Event::TaskListMarker(done) => {
                    if done {
                        base.green()
                    } else {
                        base.yellow()
                    }
                }
                Event::Start(Tag::Item) => {
                    let item = &source[range.clone()];
                    range.end = range.start + item.find(char::is_whitespace).unwrap_or(item.len());
                    base.cyan().bold()
                }
                Event::Html(_) | Event::InlineHtml(_) | Event::Rule => base.dark_gray(),
                _ => return None,
            };
            Some((range, style))
        })
        .collect()
}

fn width(g: &str, col: usize, tab: usize) -> usize {
    if g == "\t" {
        tab - col % tab
    } else {
        g.width()
    }
}
fn follow(first: usize, pos: usize, size: usize) -> usize {
    first.min(pos).max((pos + 1).saturating_sub(size))
}

impl View {
    pub fn render(&mut self, editor: &TextArea, markdown: bool, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let lines = editor.lines();
        if markdown && self.source.split('\n').ne(lines.iter().map(String::as_str)) {
            self.source = lines.join("\n");
            self.tokens = highlight(&self.source);
        }
        let cursor = editor.cursor();
        let selection = editor.selection_range();
        let tab = usize::from(editor.tab_length()).max(1);
        let digits = lines.len().to_string().len();
        let gutter = if usize::from(area.width) > digits + 3 {
            digits + 2
        } else {
            0
        };
        let cols = usize::from(area.width) - gutter;
        self.height = area.height.into();
        self.top = follow(self.top, cursor.0, self.height);
        let line = &lines[cursor.0];
        let prefix = line
            .char_indices()
            .nth(cursor.1)
            .map_or(line.len(), |(i, _)| i);
        let x = line[..prefix]
            .graphemes(true)
            .fold(0, |x, g| x + width(g, x, tab));
        self.left = follow(self.left, x, cols);
        let mut offset: usize = lines[..self.top].iter().map(|s| s.len() + 1).sum();
        let first = offset;
        let mut tokens = self.tokens.iter().filter(|(r, _)| r.end > first).peekable();
        let mut active = Vec::new();
        for (i, line) in lines.iter().enumerate().skip(self.top).take(self.height) {
            let y = area.y + (i - self.top) as u16;
            if gutter != 0 {
                buf.set_string(
                    area.x,
                    y,
                    format!(" {:>digits$} ", i + 1),
                    Style::default().dark_gray(),
                );
            }
            let mut col = 0;
            let mut ch = 0;
            for (byte, g) in line
                .grapheme_indices(true)
                .chain(std::iter::once((line.len(), " ")))
            {
                let w = width(g, col, tab);
                let pos = (i, ch);
                ch += g.chars().count();
                let x = col;
                col += w;
                if col <= self.left || w == 0 {
                    continue;
                }
                if x >= self.left + cols {
                    break;
                }
                let index = offset + byte;
                while let Some(token) = tokens.next_if(|(r, _)| r.start <= index) {
                    active.push(token)
                }
                active.retain(|(r, _)| r.end > index);
                let mut style = active
                    .iter()
                    .fold(Style::default(), |style, (_, s)| style.patch(*s));
                if selection.is_some_and(|(a, b)| a <= pos && pos < b) {
                    style = Style::default().white().on_blue();
                }
                if pos <= cursor && cursor < (i, ch) {
                    style = Style::default().black().on_cyan()
                }
                let screen_x = area.x + (gutter + x.saturating_sub(self.left)) as u16;
                if g == "\t" || x < self.left || col > self.left + cols {
                    let count = col.min(self.left + cols) - x.max(self.left);
                    buf.set_style(Rect::new(screen_x, y, count as u16, 1), style);
                } else {
                    buf.set_string(screen_x, y, g, style);
                }
            }
            offset += line.len() + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tui_textarea::CursorMove;

    fn draw(view: &mut View, editor: &TextArea, width: u16, height: u16) -> Buffer {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        view.render(editor, true, area, &mut buf);
        buf
    }

    #[test]
    fn nested_styles_and_selection_preserve_source() {
        let mut view = View::default();
        let mut editor = TextArea::new(vec![
            "# A **bold**".into(),
            "界 [link](file.md)".into(),
            "- [x] done".into(),
        ]);
        let buf = draw(&mut view, &editor, 32, 3);
        assert_eq!(buf[(3, 0)].bg, Color::Cyan);
        assert_eq!(buf[(5, 0)].fg, Color::Cyan);
        assert_eq!(buf[(9, 0)].fg, Color::Magenta);
        assert!(buf[(9, 0)].modifier.contains(Modifier::BOLD));
        assert_eq!(buf[(6, 1)].symbol(), "[");
        assert_eq!(buf[(6, 1)].fg, Color::LightBlue);
        assert_eq!(buf[(3, 2)].fg, Color::Cyan);
        assert_eq!(buf[(6, 2)].fg, Color::Green);
        editor.select_all();
        let buf = draw(&mut view, &editor, 32, 3);
        assert_eq!(buf[(9, 0)].bg, Color::Blue);
        assert_eq!(editor.lines()[0], "# A **bold**");
    }

    #[test]
    fn code_style_survives_scrolling_and_updates_on_edit() {
        let mut view = View::default();
        let mut editor = TextArea::new(vec!["```".into(), "# heading".into(), "```".into()]);
        editor.move_cursor(CursorMove::Jump(1, 9));
        let buf = draw(&mut view, &editor, 8, 1);
        assert_eq!(buf[(6, 0)].symbol(), "g");
        assert_eq!(buf[(6, 0)].fg, Color::Yellow);
        assert_eq!(buf[(7, 0)].bg, Color::Cyan);
        editor.move_cursor(CursorMove::Jump(0, 0));
        editor.insert_char('x');
        editor.move_cursor(CursorMove::Jump(1, 9));
        assert_eq!(draw(&mut view, &editor, 8, 1)[(6, 0)].fg, Color::Cyan);
    }
}

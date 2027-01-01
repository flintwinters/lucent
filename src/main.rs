mod document;
mod edit;
mod markdown;
use crossterm::{
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode as K, KeyEvent,
        KeyEventKind, KeyModifiers as M,
    },
    execute,
};
use document::Document;
use ratatui::{
    prelude::*,
    widgets::{List, ListState, Paragraph},
};
use std::{env, fs, io, path::PathBuf};

#[derive(Default)]
struct App {
    root: PathBuf,
    doc: Option<Document>,
    names: Vec<String>,
    query: String,
    selected: usize,
    status: String,
    discard: bool,
    editing: edit::Editing,
}

impl App {
    fn library(&mut self) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        let mut names = vec![];
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Ok(name) = entry.file_name().into_string()
                && let Some(title) = name.strip_suffix(".md")
                && !title.is_empty()
            {
                names.push(title.to_owned());
            }
        }
        names.sort();
        self.names = names;
        self.query.clear();
        self.selected = 0;
        self.doc = None;
        self.editing.close_document();
        Ok(())
    }

    fn matches(&self) -> Vec<&str> {
        let query = self.query.to_lowercase();
        self.names
            .iter()
            .map(String::as_str)
            .filter(|s| s.to_lowercase().contains(&query))
            .collect()
    }

    fn draw(&mut self, f: &mut Frame) {
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(f.area());
        let (title, help) = if let Some(d) = &self.doc {
            let (row, col) = d.editor.cursor();
            self.editing
                .view
                .render(&d.editor, d.markdown(), body, f.buffer_mut());
            (
                format!(
                    " {}{}   {}:{}",
                    d.path.display(),
                    if d.dirty() { " *" } else { "" },
                    row + 1,
                    col + 1
                ),
                " ^S Save   ^F Find   ^Z Undo   ^Y Redo   ^O Notes   ^Q Quit",
            )
        } else {
            let names = self.matches();
            if names.is_empty() {
                f.render_widget(
                    Paragraph::new(" Type a title and press Ctrl+N to create a note.").dark_gray(),
                    body,
                )
            } else {
                let list = List::new(names)
                    .highlight_symbol(" ▸ ")
                    .highlight_style(Style::new().black().on_cyan());
                f.render_stateful_widget(
                    list,
                    body,
                    &mut ListState::default().with_selected(Some(self.selected)),
                );
            }
            (
                format!(" LUCENT   /   {}▏", self.query),
                " Type to filter   ↑↓ Select   Enter Open   ^N Create   ^Q Quit",
            )
        };
        f.render_widget(Paragraph::new(title).black().on_cyan().bold(), header);
        f.render_widget(
            if let Some(query) = &self.editing.find {
                Paragraph::new(format!(" Find: {query}▏   Enter Search   Esc Cancel")).cyan()
            } else if self.status.is_empty() {
                Paragraph::new(help).cyan()
            } else {
                Paragraph::new(self.status.as_str()).yellow()
            },
            footer,
        );
    }

    fn key(&mut self, key: KeyEvent) -> io::Result<bool> {
        let confirmed = std::mem::take(&mut self.discard);
        self.status.clear();
        let ctrl = key.modifiers.contains(M::CONTROL);
        if self.editing.find.is_some()
            && let Some(doc) = &mut self.doc
        {
            self.status = self.editing.prompt(&mut doc.editor, key);
            return Ok(false);
        }
        let dirty = self.doc.as_ref().is_some_and(Document::dirty);
        if ctrl && key.code == K::Char('q') {
            if !dirty || confirmed {
                return Ok(true);
            }
            self.discard = true;
            self.status = " Unsaved changes. Press Ctrl+Q again to discard.".into();
        } else if let Some(doc) = &mut self.doc {
            match (ctrl, key.code) {
                (true, K::Char('s')) => {
                    doc.save()?;
                    self.status = " Saved".into();
                }
                (true, K::Char('o')) if dirty => self.status = " Save before opening notes".into(),
                (true, K::Char('o')) => self.library()?,
                _ => {
                    self.editing.input(&mut doc.editor, key);
                }
            }
        } else {
            match (ctrl, key.code) {
                (true, K::Char('n')) => {
                    let title = self.query.trim();
                    let title = title.strip_suffix(".md").unwrap_or(title).trim();
                    if title.is_empty()
                        || title.contains(['/', '\\'])
                        || title.contains(char::is_control)
                    {
                        return Err(io::Error::other("Enter a valid note title"));
                    }
                    self.doc = Some(Document::open(self.root.join(format!("{title}.md")), true)?);
                }
                (_, K::Enter) => {
                    if let Some(name) = self.matches().get(self.selected) {
                        self.doc =
                            Some(Document::open(self.root.join(format!("{name}.md")), false)?);
                    }
                }
                (_, K::Up) => self.selected = self.selected.saturating_sub(1),
                (_, K::Down) => {
                    self.selected = (self.selected + 1).min(self.matches().len().saturating_sub(1))
                }
                _ => {
                    self.selected = 0;
                    match key.code {
                        K::Backspace => {
                            self.query.pop();
                        }
                        K::Esc => self.query.clear(),
                        K::Char(c) if !ctrl => self.query.push(c),
                        _ => (),
                    }
                }
            }
        }
        Ok(false)
    }

    fn run(&mut self, terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
        loop {
            terminal.draw(|f| self.draw(f))?;
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => match self.key(k) {
                    Ok(true) => return Ok(()),
                    Err(e) => self.status = format!(" {e}"),
                    _ => (),
                },
                Event::Paste(s) => {
                    self.discard = false;
                    self.status.clear();
                    if let Some(query) = &mut self.editing.find {
                        query.push_str(s.lines().next().unwrap_or_default());
                    } else if let Some(d) = &mut self.doc {
                        self.editing.paste(&mut d.editor, &s);
                    } else {
                        self.query.extend(s.chars().filter(|c| !c.is_control()));
                        self.selected = 0;
                    }
                }
                _ => (),
            }
        }
    }
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let arg = args.next();
    if args.next().is_some() {
        return Err(io::Error::other("Open one file at a time"));
    }
    if arg.as_deref().is_some_and(|s| s == "--help" || s == "-h") {
        println!(
            "lucent [FILE]\nOpen a UTF-8 text file or browse Markdown notes in ~/Notes (LUCENT_NOTES)."
        );
        return Ok(());
    }
    let root = env::var_os("LUCENT_NOTES")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join("Notes"));
    let mut app = App {
        root,
        ..Default::default()
    };
    if let Some(path) = arg {
        app.doc = Some(Document::open(path.into(), false)?)
    } else {
        app.library()?
    }
    let mut terminal = ratatui::init();
    #[cfg(unix)]
    let enhanced = execute!(
        io::stdout(),
        event::PushKeyboardEnhancementFlags(
            event::KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
        )
    )
    .is_ok();
    let result = execute!(io::stdout(), EnableBracketedPaste).and_then(|_| app.run(&mut terminal));
    #[cfg(unix)]
    if enhanced {
        let _ = execute!(io::stdout(), event::PopKeyboardEnhancementFlags);
    }
    let cleanup = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result.and(cleanup)
}

#[test]
fn create_save_filter_and_reopen() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App {
        root: dir.path().into(),
        ..Default::default()
    };
    let ctrl = |c| KeyEvent::new(K::Char(c), M::CONTROL);
    let typed = |c| KeyEvent::new(K::Char(c), M::NONE);
    fs::write(dir.path().join("unrelated.txt"), "text")?;
    app.library()?;
    assert!(app.names.is_empty());
    for c in "a.md".chars() {
        app.key(typed(c))?;
    }
    app.key(ctrl('n'))?;
    app.key(typed('λ'))?;
    app.key(ctrl('u'))?;
    assert_eq!(app.doc.as_ref().unwrap().editor.lines(), ["λ"]);
    app.key(ctrl('z'))?;
    assert_eq!(app.doc.as_ref().unwrap().editor.lines(), [""]);
    app.key(ctrl('r'))?;
    assert_eq!(app.doc.as_ref().unwrap().editor.lines(), [""]);
    app.key(ctrl('y'))?;
    assert_eq!(app.doc.as_ref().unwrap().editor.lines(), ["λ"]);
    for c in ['z', 'Z'] {
        app.key(ctrl('z'))?;
        assert_eq!(app.doc.as_ref().unwrap().editor.lines(), [""]);
        app.key(KeyEvent::new(K::Char(c), M::CONTROL | M::SHIFT))?;
        assert_eq!(app.doc.as_ref().unwrap().editor.lines(), ["λ"]);
    }
    assert!(!app.key(ctrl('q'))?);
    app.key(ctrl('s'))?;
    app.key(ctrl('o'))?;
    app.key(typed('A'))?;
    assert_eq!(app.matches(), ["a"]);
    app.key(KeyEvent::new(K::Enter, M::NONE))?;
    assert_eq!(app.doc.as_ref().unwrap().editor.lines(), ["λ"]);
    assert!(app.key(ctrl('q'))?);
    Ok(())
}

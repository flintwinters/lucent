use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;
use tui_textarea::TextArea;

pub struct Document {
    pub path: PathBuf,
    pub editor: TextArea<'static>,
    original: Option<String>,
    newline: &'static str,
}

fn read(path: &PathBuf) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn require_markdown(path: &std::path::Path) -> io::Result<()> {
    if path.extension().is_some_and(|ext| ext == "md") {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Lucent opens only .md files",
        ))
    }
}

impl Document {
    pub fn open(path: PathBuf, new_note: bool) -> io::Result<Self> {
        require_markdown(&path)?;
        let exists = path.try_exists()?;
        if new_note && exists {
            return Err(io::Error::other("Note already exists"));
        }
        let path = if exists {
            let target = path.canonicalize()?;
            require_markdown(&target)?;
            target
        } else {
            path
        };
        let original = if exists { read(&path)? } else { None };
        let text = original.as_deref().unwrap_or_default();
        if text.contains('\0') {
            return Err(io::Error::other("Binary file"));
        }
        let newline = if text.contains("\r\n") && !text.replace("\r\n", "").contains('\n') {
            "\r\n"
        } else {
            "\n"
        };
        let mut editor = TextArea::new(text.split(newline).map(String::from).collect());
        editor.set_line_number_style(
            ratatui::style::Style::default().fg(ratatui::style::Color::DarkGray),
        );
        editor.set_cursor_line_style(Default::default());
        Ok(Self {
            path,
            editor,
            original,
            newline,
        })
    }
    pub fn dirty(&self) -> bool {
        self.original.as_ref().is_none_or(|s| {
            self.editor
                .lines()
                .iter()
                .map(String::as_str)
                .ne(s.split(self.newline))
        })
    }
    pub fn save(&mut self) -> io::Result<()> {
        let text = self.editor.lines().join(self.newline);
        let mut file = NamedTempFile::new_in(self.path.parent().unwrap())?;
        file.write_all(text.as_bytes())?;
        if self.original.is_some() {
            if read(&self.path)? != self.original {
                return Err(io::Error::other("File changed on disk"));
            }
            file.as_file()
                .set_permissions(fs::metadata(&self.path)?.permissions())?;
            file.persist(&self.path)?;
        } else {
            file.persist_noclobber(&self.path)?;
        }
        self.original = Some(text);
        Ok(())
    }
}

#[test]
fn preserves_endings_and_refuses_external_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.md");
    fs::write(&path, "one\r\n").unwrap();
    let mut doc = Document::open(path.clone(), false).unwrap();
    doc.editor.insert_str("λ");
    doc.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "λone\r\n");
    fs::write(&path, "external").unwrap();
    assert!(doc.save().is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "external");
}

#[test]
fn rejects_non_markdown_before_reading_or_creating() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["notes", "notes.txt", "notes.md.bak", ".md"] {
        let path = dir.path().join(name);
        assert!(Document::open(path.clone(), false).is_err());
        assert!(!path.exists());
        fs::write(&path, "text").unwrap();
        assert!(Document::open(path, false).is_err());
    }
}

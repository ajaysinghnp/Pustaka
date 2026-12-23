//! Persistent per-document free text annotations.
//!
//! Stores normalized intrinsic-page anchors, styling, and escaped annotation
//! text grouped by canonical document path.

use std::fs;
use std::path::{Path, PathBuf};

use pustaka_contract::{InkColor, PageTextAnnotation, TextAnnotationId};

const DEFAULT_DOCUMENT_LIMIT: usize = 100;
const MAX_NOTES_PER_DOCUMENT: usize = 500;
const MAX_NOTE_CHARS: usize = 4_000;

#[derive(Debug, Clone)]
pub struct TextNoteStore {
    entries: Vec<(PathBuf, Vec<PageTextAnnotation>)>,
    document_limit: usize,
}

impl Default for TextNoteStore {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            document_limit: DEFAULT_DOCUMENT_LIMIT,
        }
    }
}

impl TextNoteStore {
    pub fn load(path: &Path) -> Self {
        let mut store = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let mut parts = line.splitn(8, '\t');
                let Some(page) = parts.next().and_then(|v| v.parse::<u32>().ok()) else {
                    continue;
                };
                let Some(id) = parts
                    .next()
                    .and_then(|v| v.parse::<TextAnnotationId>().ok())
                else {
                    continue;
                };
                let Some(x) = parts.next().and_then(|v| v.parse::<f32>().ok()) else {
                    continue;
                };
                let Some(y) = parts.next().and_then(|v| v.parse::<f32>().ok()) else {
                    continue;
                };
                let Some(color) = parts.next().and_then(InkColor::from_key) else {
                    continue;
                };
                let Some(size) = parts.next().and_then(|v| v.parse::<f32>().ok()) else {
                    continue;
                };
                let Some(text) = parts.next().map(unescape_text) else {
                    continue;
                };
                let Some(document) = parts
                    .next()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                else {
                    continue;
                };
                if !x.is_finite()
                    || !y.is_finite()
                    || !size.is_finite()
                    || !(0.0..=1.0).contains(&x)
                    || !(0.0..=1.0).contains(&y)
                    || text.trim().is_empty()
                {
                    continue;
                }
                store.add_note(
                    PathBuf::from(document),
                    PageTextAnnotation {
                        id,
                        page_index: page,
                        x,
                        y,
                        text: text.chars().take(MAX_NOTE_CHARS).collect(),
                        color,
                        size: size.clamp(0.008, 0.25),
                    },
                );
            }
        }
        store
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::new();
        for (document, notes) in &self.entries {
            for note in notes {
                out.push_str(&note.page_index.to_string());
                out.push('\t');
                out.push_str(&note.id.to_string());
                out.push('\t');
                out.push_str(&note.x.to_string());
                out.push('\t');
                out.push_str(&note.y.to_string());
                out.push('\t');
                out.push_str(note.color.as_key());
                out.push('\t');
                out.push_str(&note.size.to_string());
                out.push('\t');
                out.push_str(&escape_text(&note.text));
                out.push('\t');
                out.push_str(&document.to_string_lossy());
                out.push('\n');
            }
        }
        fs::write(path, out)
    }

    pub fn get(&self, document: &Path) -> Vec<PageTextAnnotation> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == document)
            .map(|(_, notes)| notes.clone())
            .unwrap_or_default()
    }

    pub fn replace(&mut self, document: &Path, notes: &[PageTextAnnotation]) {
        self.entries.retain(|(existing, _)| existing != document);
        let mut cleaned: Vec<PageTextAnnotation> = notes
            .iter()
            .filter_map(clean_note)
            .take(MAX_NOTES_PER_DOCUMENT)
            .collect();
        if cleaned.is_empty() {
            return;
        }
        cleaned.truncate(MAX_NOTES_PER_DOCUMENT);
        self.entries.insert(0, (document.to_path_buf(), cleaned));
        self.entries.truncate(self.document_limit);
    }

    pub fn entries(&self) -> &[(PathBuf, Vec<PageTextAnnotation>)] {
        &self.entries
    }

    fn add_note(&mut self, document: PathBuf, note: PageTextAnnotation) {
        if let Some((_, notes)) = self
            .entries
            .iter_mut()
            .find(|(existing, _)| existing == &document)
        {
            if notes.len() < MAX_NOTES_PER_DOCUMENT {
                notes.push(note);
            }
            return;
        }
        if self.entries.len() >= self.document_limit {
            self.entries.pop();
        }
        self.entries.insert(0, (document, vec![note]));
    }
}

fn clean_note(note: &PageTextAnnotation) -> Option<PageTextAnnotation> {
    let text = note.text.trim();
    if text.is_empty()
        || !note.x.is_finite()
        || !note.y.is_finite()
        || !note.size.is_finite()
        || !(0.0..=1.0).contains(&note.x)
        || !(0.0..=1.0).contains(&note.y)
    {
        return None;
    }
    Some(PageTextAnnotation {
        id: note.id,
        page_index: note.page_index,
        x: note.x,
        y: note.y,
        text: text.chars().take(MAX_NOTE_CHARS).collect(),
        color: note.color,
        size: note.size.clamp(0.008, 0.25),
    })
}

fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("pustaka-{name}-{nanos}.txt"))
    }

    fn note(id: u64, page: u32, text: &str) -> PageTextAnnotation {
        PageTextAnnotation {
            id,
            page_index: page,
            x: 0.2,
            y: 0.3,
            text: text.to_string(),
            color: InkColor::Blue,
            size: 0.035,
        }
    }

    #[test]
    fn round_trips_multiline_notes_grouped_by_document() {
        let path = temp_path("text-notes");
        let mut store = TextNoteStore::default();
        store.replace(
            Path::new("/books/a.pdf"),
            &[note(1, 0, "First line\nSecond line"), note(2, 1, "Another")],
        );
        store.replace(Path::new("/books/b.pdf"), &[note(3, 2, "B")]);
        store.save(&path).expect("save notes");

        let loaded = TextNoteStore::load(&path);
        assert_eq!(
            loaded.get(Path::new("/books/a.pdf")),
            store.get(Path::new("/books/a.pdf"))
        );
        assert_eq!(
            loaded.get(Path::new("/books/b.pdf")),
            store.get(Path::new("/books/b.pdf"))
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn replace_ignores_blank_and_out_of_range_notes() {
        let path = temp_path("text-notes-bad");
        fs::write(
            &path,
            "0\t1\t0.2\t0.3\tblue\t0.035\tHello\t/books/a.pdf\n1\t2\t1.4\t0.3\tblue\t0.035\tBad\t/books/a.pdf\n2\t3\t0.2\t0.3\tgreen\t0.035\t\t/books/a.pdf\n",
        )
        .expect("write notes");
        let mut store = TextNoteStore::load(&path);
        assert_eq!(store.get(Path::new("/books/a.pdf")).len(), 1);
        store.replace(Path::new("/books/a.pdf"), &[]);
        assert!(store.get(Path::new("/books/a.pdf")).is_empty());
        let _ = fs::remove_file(path);
    }
}

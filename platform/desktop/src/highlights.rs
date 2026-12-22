//! Persistent per-document text highlights.
//!
//! Stores page character ranges plus a color key, grouped by document path.
//! Geometry is re-derived from the core page text on load, so highlights stay
//! aligned with page rotation and extraction updates.

use std::fs;
use std::path::{Path, PathBuf};

use pustaka_contract::{HighlightColor, TextHighlight, TextRange};

const DEFAULT_DOCUMENT_LIMIT: usize = 100;
const MAX_HIGHLIGHTS_PER_DOCUMENT: usize = 500;

#[derive(Debug, Clone)]
pub struct HighlightStore {
    entries: Vec<(PathBuf, Vec<TextHighlight>)>,
    document_limit: usize,
}

impl Default for HighlightStore {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            document_limit: DEFAULT_DOCUMENT_LIMIT,
        }
    }
}

impl HighlightStore {
    pub fn load(path: &Path) -> Self {
        let mut store = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let mut parts = line.splitn(5, '\t');
                let Some(page) = parts.next().and_then(|v| v.parse::<u32>().ok()) else {
                    continue;
                };
                let Some(start) = parts.next().and_then(|v| v.parse::<usize>().ok()) else {
                    continue;
                };
                let Some(end) = parts.next().and_then(|v| v.parse::<usize>().ok()) else {
                    continue;
                };
                let Some(color) = parts.next().and_then(HighlightColor::from_key) else {
                    continue;
                };
                let Some(document) = parts
                    .next()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                else {
                    continue;
                };
                if start >= end {
                    continue;
                }
                store.add_highlight(
                    PathBuf::from(document),
                    TextHighlight {
                        page_index: page,
                        range: TextRange { start, end },
                        color,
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
        for (document, highlights) in &self.entries {
            for highlight in highlights {
                out.push_str(&highlight.page_index.to_string());
                out.push('\t');
                out.push_str(&highlight.range.start.to_string());
                out.push('\t');
                out.push_str(&highlight.range.end.to_string());
                out.push('\t');
                out.push_str(highlight.color.as_key());
                out.push('\t');
                out.push_str(&document.to_string_lossy());
                out.push('\n');
            }
        }
        fs::write(path, out)
    }

    pub fn get(&self, document: &Path) -> Vec<TextHighlight> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == document)
            .map(|(_, highlights)| highlights.clone())
            .unwrap_or_default()
    }

    /// Replace all highlights for one document. An empty slice removes the
    /// document entry entirely.
    pub fn replace(&mut self, document: &Path, highlights: &[TextHighlight]) {
        self.entries.retain(|(existing, _)| existing != document);
        if highlights.is_empty() {
            return;
        }
        let mut cleaned: Vec<TextHighlight> = highlights
            .iter()
            .copied()
            .filter(|highlight| !highlight.range.is_empty())
            .take(MAX_HIGHLIGHTS_PER_DOCUMENT)
            .collect();
        if cleaned.is_empty() {
            return;
        }
        cleaned.truncate(MAX_HIGHLIGHTS_PER_DOCUMENT);
        self.entries.insert(0, (document.to_path_buf(), cleaned));
        self.entries.truncate(self.document_limit);
    }

    pub fn entries(&self) -> &[(PathBuf, Vec<TextHighlight>)] {
        &self.entries
    }

    fn add_highlight(&mut self, document: PathBuf, highlight: TextHighlight) {
        if let Some((_, highlights)) = self
            .entries
            .iter_mut()
            .find(|(existing, _)| existing == &document)
        {
            if highlights.len() < MAX_HIGHLIGHTS_PER_DOCUMENT {
                highlights.push(highlight);
            }
            return;
        }
        if self.entries.len() >= self.document_limit {
            self.entries.pop();
        }
        self.entries.insert(0, (document, vec![highlight]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pustaka_contract::HighlightColor;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("pustaka-{name}-{nanos}.txt"))
    }

    fn highlight(
        page_index: u32,
        start: usize,
        end: usize,
        color: HighlightColor,
    ) -> TextHighlight {
        TextHighlight {
            page_index,
            range: TextRange { start, end },
            color,
        }
    }

    #[test]
    fn round_trips_highlights_grouped_by_document() {
        let path = temp_path("highlights");
        let mut store = HighlightStore::default();
        store.replace(
            Path::new("/books/a.pdf"),
            &[
                highlight(0, 3, 9, HighlightColor::Yellow),
                highlight(2, 10, 14, HighlightColor::Pink),
            ],
        );
        store.replace(
            Path::new("/books/b.pdf"),
            &[highlight(1, 0, 4, HighlightColor::Green)],
        );
        store.save(&path).expect("save highlights");

        let loaded = HighlightStore::load(&path);
        assert_eq!(
            loaded.get(Path::new("/books/a.pdf")),
            store.get(Path::new("/books/a.pdf"))
        );
        assert_eq!(
            loaded.get(Path::new("/books/b.pdf")),
            store.get(Path::new("/books/b.pdf"))
        );
        assert_eq!(loaded.entries().len(), 2);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn replace_removes_and_ignores_malformed_lines() {
        let path = temp_path("highlights-bad");
        fs::write(
            &path,
            "0\t1\t5\tyellow\t/books/a.pdf\nbad\n1\t6\t2\tpink\t/books/a.pdf\n1\t2\t4\torange\t/books/a.pdf\n",
        )
        .expect("write highlights");
        let mut store = HighlightStore::load(&path);
        assert_eq!(
            store.get(Path::new("/books/a.pdf")),
            vec![highlight(0, 1, 5, HighlightColor::Yellow)]
        );
        store.replace(Path::new("/books/a.pdf"), &[]);
        assert!(store.get(Path::new("/books/a.pdf")).is_empty());
        assert!(store.entries().is_empty());
        let _ = fs::remove_file(path);
    }
}

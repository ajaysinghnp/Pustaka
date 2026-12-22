//! Persistent per-document page comments.
//!
//! Stores anchored comments grouped by canonical document path. Comment text
//! is escaped so multi-line notes survive the line-oriented file format.

use std::fs;
use std::path::{Path, PathBuf};

use pustaka_contract::{CommentId, PageComment};

const DEFAULT_DOCUMENT_LIMIT: usize = 100;
const MAX_COMMENTS_PER_DOCUMENT: usize = 500;
const MAX_COMMENT_CHARS: usize = 4_000;

#[derive(Debug, Clone)]
pub struct CommentStore {
    entries: Vec<(PathBuf, Vec<PageComment>)>,
    document_limit: usize,
}

impl Default for CommentStore {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            document_limit: DEFAULT_DOCUMENT_LIMIT,
        }
    }
}

impl CommentStore {
    pub fn load(path: &Path) -> Self {
        let mut store = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let mut parts = line.splitn(6, '\t');
                let Some(page) = parts.next().and_then(|v| v.parse::<u32>().ok()) else {
                    continue;
                };
                let Some(id) = parts.next().and_then(|v| v.parse::<CommentId>().ok()) else {
                    continue;
                };
                let Some(x) = parts.next().and_then(|v| v.parse::<f32>().ok()) else {
                    continue;
                };
                let Some(y) = parts.next().and_then(|v| v.parse::<f32>().ok()) else {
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
                if !x.is_finite() || !y.is_finite() || !(0.0..=1.0).contains(&x) {
                    continue;
                }
                if !(0.0..=1.0).contains(&y) || text.trim().is_empty() {
                    continue;
                }
                store.add_comment(
                    PathBuf::from(document),
                    PageComment {
                        id,
                        page_index: page,
                        x,
                        y,
                        text: text.chars().take(MAX_COMMENT_CHARS).collect(),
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
        for (document, comments) in &self.entries {
            for comment in comments {
                out.push_str(&comment.page_index.to_string());
                out.push('\t');
                out.push_str(&comment.id.to_string());
                out.push('\t');
                out.push_str(&comment.x.to_string());
                out.push('\t');
                out.push_str(&comment.y.to_string());
                out.push('\t');
                out.push_str(&escape_text(&comment.text));
                out.push('\t');
                out.push_str(&document.to_string_lossy());
                out.push('\n');
            }
        }
        fs::write(path, out)
    }

    pub fn get(&self, document: &Path) -> Vec<PageComment> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == document)
            .map(|(_, comments)| comments.clone())
            .unwrap_or_default()
    }

    /// Replace all comments for one document. An empty slice removes the
    /// document entry entirely.
    pub fn replace(&mut self, document: &Path, comments: &[PageComment]) {
        self.entries.retain(|(existing, _)| existing != document);
        let mut cleaned: Vec<PageComment> = comments
            .iter()
            .filter(|comment| {
                comment.x.is_finite()
                    && comment.y.is_finite()
                    && (0.0..=1.0).contains(&comment.x)
                    && (0.0..=1.0).contains(&comment.y)
                    && !comment.text.trim().is_empty()
            })
            .take(MAX_COMMENTS_PER_DOCUMENT)
            .map(|comment| {
                let mut comment = comment.clone();
                comment.text = comment.text.chars().take(MAX_COMMENT_CHARS).collect();
                comment
            })
            .collect();
        if cleaned.is_empty() {
            return;
        }
        cleaned.truncate(MAX_COMMENTS_PER_DOCUMENT);
        self.entries.insert(0, (document.to_path_buf(), cleaned));
        self.entries.truncate(self.document_limit);
    }

    pub fn entries(&self) -> &[(PathBuf, Vec<PageComment>)] {
        &self.entries
    }

    fn add_comment(&mut self, document: PathBuf, comment: PageComment) {
        if let Some((_, comments)) = self
            .entries
            .iter_mut()
            .find(|(existing, _)| existing == &document)
        {
            if comments.len() < MAX_COMMENTS_PER_DOCUMENT {
                comments.push(comment);
            }
            return;
        }
        if self.entries.len() >= self.document_limit {
            self.entries.pop();
        }
        self.entries.insert(0, (document, vec![comment]));
    }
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

    fn temp_path(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("pustaka-{name}-{nanos}.txt"))
    }

    fn comment(id: CommentId, page_index: u32, x: f32, y: f32, text: &str) -> PageComment {
        PageComment {
            id,
            page_index,
            x,
            y,
            text: text.to_string(),
        }
    }

    #[test]
    fn round_trips_comments_with_multiline_text_and_tabs() {
        let path = temp_path("comments");
        let mut store = CommentStore::default();
        store.replace(
            Path::new("/books/a.pdf"),
            &[
                comment(1, 0, 0.25, 0.75, "First line\nSecond\tline \\ end"),
                comment(2, 3, 0.5, 0.1, "A note on page 4"),
            ],
        );
        store.replace(
            Path::new("/books/b.pdf"),
            &[comment(1, 1, 0.2, 0.2, "Other document")],
        );
        store.save(&path).expect("save comments");

        let loaded = CommentStore::load(&path);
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
        let path = temp_path("comments-bad");
        fs::write(
            &path,
            "0\t1\t0.2\t0.4\tNote\t/books/a.pdf\nbad\n1\t2\t2.0\t0.4\tOut of range\t/books/a.pdf\n1\t3\t0.1\t0.1\t\t/books/a.pdf\n",
        )
        .expect("write comments");
        let mut store = CommentStore::load(&path);
        assert_eq!(
            store.get(Path::new("/books/a.pdf")),
            vec![comment(1, 0, 0.2, 0.4, "Note")]
        );
        store.replace(Path::new("/books/a.pdf"), &[]);
        assert!(store.get(Path::new("/books/a.pdf")).is_empty());
        assert!(store.entries().is_empty());
        let _ = fs::remove_file(path);
    }
}

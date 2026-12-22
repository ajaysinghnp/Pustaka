//! Persistent per-document page bookmarks.
//!
//! A bookmark marks a page index for a document (rendered by the shell as a
//! physical ribbon on the page). Stored as small lines in the app data
//! directory (`page<TAB>path`), most-recently-updated documents first,
//! deduplicated, sorted, and capped. Kept dependency free like the other
//! platform stores.

use std::fs;
use std::path::{Path, PathBuf};

use pustaka_contract::PageIndex;

const DEFAULT_LIMIT: usize = 100;
const MAX_BOOKMARKS_PER_DOCUMENT: usize = 200;

#[derive(Debug, Clone)]
pub struct BookmarkStore {
    entries: Vec<(PathBuf, Vec<PageIndex>)>,
    limit: usize,
}

impl Default for BookmarkStore {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            limit: DEFAULT_LIMIT,
        }
    }
}

impl BookmarkStore {
    pub fn load(path: &Path) -> Self {
        let mut store = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let mut parts = line.splitn(2, '\t');
                let Some(page) = parts.next().and_then(|value| value.parse::<u32>().ok()) else {
                    continue;
                };
                let Some(document) = parts
                    .next()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                else {
                    continue;
                };
                store.add_page(PathBuf::from(document), page);
            }
        }
        store
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::new();
        for (document, pages) in &self.entries {
            for page in pages {
                out.push_str(&page.to_string());
                out.push('\t');
                out.push_str(&document.to_string_lossy());
                out.push('\n');
            }
        }
        fs::write(path, out)
    }

    pub fn pages_for(&self, document: &Path) -> Vec<PageIndex> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == document)
            .map(|(_, pages)| pages.clone())
            .unwrap_or_default()
    }

    /// Replace all bookmarks for one document. An empty slice removes the
    /// document entry entirely.
    pub fn replace(&mut self, document: &Path, pages: &[PageIndex]) {
        self.entries.retain(|(existing, _)| existing != document);
        let mut cleaned: Vec<PageIndex> = pages.to_vec();
        cleaned.sort_unstable();
        cleaned.dedup();
        cleaned.truncate(MAX_BOOKMARKS_PER_DOCUMENT);
        if cleaned.is_empty() {
            return;
        }
        self.entries.insert(0, (document.to_path_buf(), cleaned));
        self.entries.truncate(self.limit);
    }

    fn add_page(&mut self, document: PathBuf, page: PageIndex) {
        if let Some((_, pages)) = self
            .entries
            .iter_mut()
            .find(|(existing, _)| existing == &document)
        {
            if !pages.contains(&page) && pages.len() < MAX_BOOKMARKS_PER_DOCUMENT {
                pages.push(page);
                pages.sort_unstable();
            }
            return;
        }
        if self.entries.len() >= self.limit {
            self.entries.pop();
        }
        self.entries.insert(0, (document, vec![page]));
    }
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

    #[test]
    fn round_trips_sorted_deduplicated_bookmarks() {
        let path = temp_path("bookmarks");
        let mut store = BookmarkStore::default();
        store.replace(Path::new("/books/a.pdf"), &[9, 2, 2, 5]);
        store.replace(Path::new("/books/b.pdf"), &[0]);
        store.save(&path).expect("save bookmarks");

        let loaded = BookmarkStore::load(&path);
        assert_eq!(loaded.pages_for(Path::new("/books/a.pdf")), vec![2, 5, 9]);
        assert_eq!(loaded.pages_for(Path::new("/books/b.pdf")), vec![0]);
        assert!(loaded.pages_for(Path::new("/books/missing.pdf")).is_empty());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn replacing_with_empty_removes_document_and_bad_lines_are_skipped() {
        let path = temp_path("bookmarks-bad");
        fs::write(&path, "nope\t/books/a.pdf\n3\t\n7\t/books/a.pdf\n").expect("seed file");
        let mut store = BookmarkStore::load(&path);
        assert_eq!(store.pages_for(Path::new("/books/a.pdf")), vec![7]);

        store.replace(Path::new("/books/a.pdf"), &[]);
        assert!(store.pages_for(Path::new("/books/a.pdf")).is_empty());
        let _ = fs::remove_file(path);
    }
}

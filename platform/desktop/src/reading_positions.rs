//! Persistent per-document reading positions.
//!
//! Stored as small lines in the app data directory (`kind<TAB>page<TAB>path`),
//! most-recently-updated first, deduplicated, and capped. Kept dependency free.

use std::fs;
use std::path::{Path, PathBuf};

use pustaka_contract::PageIndex;

const DEFAULT_LIMIT: usize = 100;

/// Where the reader left a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadingPosition {
    pub page_index: PageIndex,
    pub at_front_cover: bool,
    pub at_back_cover: bool,
}

impl Default for ReadingPosition {
    fn default() -> Self {
        Self {
            page_index: 0,
            at_front_cover: true,
            at_back_cover: false,
        }
    }
}

impl ReadingPosition {
    pub fn on_page(page_index: PageIndex) -> Self {
        Self {
            page_index,
            at_front_cover: false,
            at_back_cover: false,
        }
    }

    pub fn front_cover() -> Self {
        Self::default()
    }

    pub fn back_cover(page_index: PageIndex) -> Self {
        Self {
            page_index,
            at_front_cover: false,
            at_back_cover: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReadingPositions {
    entries: Vec<(PathBuf, ReadingPosition)>,
    limit: usize,
}

impl Default for ReadingPositions {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            limit: DEFAULT_LIMIT,
        }
    }
}

impl ReadingPositions {
    pub fn load(path: &Path) -> Self {
        let mut positions = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let mut parts = line.splitn(3, '\t');
                let Some(kind) = parts.next() else { continue };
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
                let position = match kind.trim() {
                    "front" => ReadingPosition::front_cover(),
                    "back" => ReadingPosition::back_cover(page),
                    "page" => ReadingPosition::on_page(page),
                    _ => continue,
                };
                let document = PathBuf::from(document);
                if positions
                    .entries
                    .iter()
                    .any(|(existing, _)| existing == &document)
                {
                    continue;
                }
                positions.entries.push((document, position));
                positions.entries.truncate(positions.limit);
            }
        }
        positions
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::new();
        for (document, position) in &self.entries {
            let kind = if position.at_front_cover {
                "front"
            } else if position.at_back_cover {
                "back"
            } else {
                "page"
            };
            out.push_str(kind);
            out.push('\t');
            out.push_str(&position.page_index.to_string());
            out.push('\t');
            out.push_str(&document.to_string_lossy());
            out.push('\n');
        }
        fs::write(path, out)
    }

    pub fn get(&self, document: &Path) -> Option<ReadingPosition> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == document)
            .map(|(_, position)| *position)
    }

    pub fn set(&mut self, document: PathBuf, position: ReadingPosition) {
        self.set_in_memory(document, position);
    }

    pub fn entries(&self) -> &[(PathBuf, ReadingPosition)] {
        &self.entries
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    fn set_in_memory(&mut self, document: PathBuf, position: ReadingPosition) {
        self.entries.retain(|(existing, _)| existing != &document);
        self.entries.insert(0, (document, position));
        self.entries.truncate(self.limit);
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
    fn round_trips_reading_positions_and_covers() {
        let path = temp_path("positions");
        let mut positions = ReadingPositions::default();
        positions.set(PathBuf::from("/books/a.pdf"), ReadingPosition::on_page(7));
        positions.set(
            PathBuf::from("/books/b.pdf"),
            ReadingPosition::front_cover(),
        );
        positions.set(
            PathBuf::from("/books/c.pdf"),
            ReadingPosition::back_cover(11),
        );
        positions.save(&path).expect("save positions");

        let loaded = ReadingPositions::load(&path);
        assert_eq!(
            loaded.get(Path::new("/books/a.pdf")),
            Some(ReadingPosition::on_page(7))
        );
        assert_eq!(
            loaded.get(Path::new("/books/b.pdf")),
            Some(ReadingPosition::front_cover())
        );
        assert_eq!(
            loaded.get(Path::new("/books/c.pdf")),
            Some(ReadingPosition::back_cover(11))
        );
        // Most recently updated appears first.
        assert_eq!(loaded.entries()[0].0, PathBuf::from("/books/c.pdf"));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn updates_deduplicate_and_ignore_malformed_lines() {
        let path = temp_path("positions-bad");
        fs::write(
            &path,
            "page\t3\t/books/a.pdf\nnonsense\npage\tbad\t/books/b.pdf\nfront\t0\t/books/b.pdf\n",
        )
        .expect("write positions");
        let mut loaded = ReadingPositions::load(&path);
        assert_eq!(
            loaded.get(Path::new("/books/a.pdf")),
            Some(ReadingPosition::on_page(3))
        );
        assert_eq!(
            loaded.get(Path::new("/books/b.pdf")),
            Some(ReadingPosition::front_cover())
        );
        loaded.set(PathBuf::from("/books/a.pdf"), ReadingPosition::on_page(9));
        assert_eq!(loaded.entries().len(), 2);
        assert_eq!(loaded.entries()[0].0, PathBuf::from("/books/a.pdf"));
        assert_eq!(
            loaded.get(Path::new("/books/a.pdf")),
            Some(ReadingPosition::on_page(9))
        );
        let _ = fs::remove_file(path);
    }
}

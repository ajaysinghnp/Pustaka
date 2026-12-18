//! Tiny recent-files store.
//!
//! One path per line, most-recent first, deduplicated, capped. Kept dependency
//! free on purpose; swap for a richer settings store later if needed.

use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_LIMIT: usize = 10;

#[derive(Debug, Clone)]
pub struct RecentFiles {
    entries: Vec<PathBuf>,
    limit: usize,
}

impl Default for RecentFiles {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            limit: DEFAULT_LIMIT,
        }
    }
}

impl RecentFiles {
    pub fn load(path: &Path) -> Self {
        let mut recent = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                recent.push_without_save(PathBuf::from(trimmed));
            }
        }
        recent
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::new();
        for entry in &self.entries {
            out.push_str(&entry.to_string_lossy());
            out.push('\n');
        }
        fs::write(path, out)
    }

    pub fn add(&mut self, path: PathBuf) {
        self.push_without_save(path);
    }

    pub fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    fn push_without_save(&mut self, path: PathBuf) {
        self.entries.retain(|existing| existing != &path);
        self.entries.insert(0, path);
        self.entries.truncate(self.limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_deduplicates_and_moves_to_front() {
        let mut recent = RecentFiles::default();
        recent.add(PathBuf::from("/a.pdf"));
        recent.add(PathBuf::from("/b.pdf"));
        recent.add(PathBuf::from("/a.pdf"));
        assert_eq!(
            recent.entries(),
            &[PathBuf::from("/a.pdf"), PathBuf::from("/b.pdf")]
        );
    }

    #[test]
    fn limit_is_enforced() {
        let mut recent = RecentFiles {
            entries: Vec::new(),
            limit: 2,
        };
        recent.add(PathBuf::from("/a.pdf"));
        recent.add(PathBuf::from("/b.pdf"));
        recent.add(PathBuf::from("/c.pdf"));
        assert_eq!(recent.entries().len(), 2);
        assert_eq!(recent.entries()[0], PathBuf::from("/c.pdf"));
    }
}

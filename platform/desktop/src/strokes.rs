//! Persistent per-document freehand page strokes.
//!
//! Stores normalized intrinsic-page points plus color and width, grouped by
//! canonical document path. The line format keeps one stroke per line:
//! `page \t color \t width \t x,y;x,y... \t document`.

use std::fs;
use std::path::{Path, PathBuf};

use pustaka_contract::{InkColor, NormalizedPoint, PageStroke};

const DEFAULT_DOCUMENT_LIMIT: usize = 100;
const MAX_STROKES_PER_DOCUMENT: usize = 500;
const MAX_POINTS_PER_STROKE: usize = 2_000;

#[derive(Debug, Clone)]
pub struct StrokeStore {
    entries: Vec<(PathBuf, Vec<PageStroke>)>,
    document_limit: usize,
}

impl Default for StrokeStore {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            document_limit: DEFAULT_DOCUMENT_LIMIT,
        }
    }
}

impl StrokeStore {
    pub fn load(path: &Path) -> Self {
        let mut store = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let mut parts = line.splitn(5, '\t');
                let Some(page) = parts.next().and_then(|v| v.parse::<u32>().ok()) else {
                    continue;
                };
                let Some(color) = parts.next().and_then(InkColor::from_key) else {
                    continue;
                };
                let Some(width) = parts.next().and_then(|v| v.parse::<f32>().ok()) else {
                    continue;
                };
                let Some(points) = parts.next().map(parse_points) else {
                    continue;
                };
                let Some(document) = parts
                    .next()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                else {
                    continue;
                };
                if !width.is_finite() || points.len() < 2 {
                    continue;
                }
                store.add_stroke(
                    PathBuf::from(document),
                    PageStroke {
                        page_index: page,
                        color,
                        width: width.clamp(0.0005, 0.06),
                        points,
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
        for (document, strokes) in &self.entries {
            for stroke in strokes {
                out.push_str(&stroke.page_index.to_string());
                out.push('\t');
                out.push_str(stroke.color.as_key());
                out.push('\t');
                out.push_str(&stroke.width.to_string());
                out.push('\t');
                out.push_str(&format_points(&stroke.points));
                out.push('\t');
                out.push_str(&document.to_string_lossy());
                out.push('\n');
            }
        }
        fs::write(path, out)
    }

    pub fn get(&self, document: &Path) -> Vec<PageStroke> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == document)
            .map(|(_, strokes)| strokes.clone())
            .unwrap_or_default()
    }

    pub fn replace(&mut self, document: &Path, strokes: &[PageStroke]) {
        self.entries.retain(|(existing, _)| existing != document);
        let mut cleaned: Vec<PageStroke> = strokes
            .iter()
            .filter_map(clean_stroke)
            .take(MAX_STROKES_PER_DOCUMENT)
            .collect();
        if cleaned.is_empty() {
            return;
        }
        cleaned.truncate(MAX_STROKES_PER_DOCUMENT);
        self.entries.insert(0, (document.to_path_buf(), cleaned));
        self.entries.truncate(self.document_limit);
    }

    pub fn entries(&self) -> &[(PathBuf, Vec<PageStroke>)] {
        &self.entries
    }

    fn add_stroke(&mut self, document: PathBuf, stroke: PageStroke) {
        if let Some((_, strokes)) = self
            .entries
            .iter_mut()
            .find(|(existing, _)| existing == &document)
        {
            if strokes.len() < MAX_STROKES_PER_DOCUMENT {
                strokes.push(stroke);
            }
            return;
        }
        if self.entries.len() >= self.document_limit {
            self.entries.pop();
        }
        self.entries.insert(0, (document, vec![stroke]));
    }
}

fn clean_stroke(stroke: &PageStroke) -> Option<PageStroke> {
    if !stroke.width.is_finite() || stroke.points.len() < 2 {
        return None;
    }
    let points: Vec<NormalizedPoint> = stroke
        .points
        .iter()
        .filter(|point| {
            point.x.is_finite()
                && point.y.is_finite()
                && (0.0..=1.0).contains(&point.x)
                && (0.0..=1.0).contains(&point.y)
        })
        .take(MAX_POINTS_PER_STROKE)
        .copied()
        .collect();
    if points.len() < 2 {
        return None;
    }
    Some(PageStroke {
        page_index: stroke.page_index,
        color: stroke.color,
        width: stroke.width.clamp(0.0005, 0.06),
        points,
    })
}

fn format_points(points: &[NormalizedPoint]) -> String {
    let mut out = String::new();
    for (index, point) in points.iter().enumerate() {
        if index > 0 {
            out.push(';');
        }
        out.push_str(&format!("{:.5},{:.5}", point.x, point.y));
    }
    out
}

fn parse_points(raw: &str) -> Vec<NormalizedPoint> {
    raw.split(';')
        .filter_map(|pair| {
            let (x, y) = pair.split_once(',')?;
            let x = x.trim().parse::<f32>().ok()?;
            let y = y.trim().parse::<f32>().ok()?;
            if x.is_finite()
                && y.is_finite()
                && (0.0..=1.0).contains(&x)
                && (0.0..=1.0).contains(&y)
            {
                Some(NormalizedPoint { x, y })
            } else {
                None
            }
        })
        .take(MAX_POINTS_PER_STROKE)
        .collect()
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

    fn stroke(page_index: u32) -> PageStroke {
        PageStroke {
            page_index,
            color: InkColor::Red,
            width: 0.006,
            points: vec![
                NormalizedPoint { x: 0.1, y: 0.2 },
                NormalizedPoint { x: 0.3, y: 0.4 },
            ],
        }
    }

    #[test]
    fn round_trips_strokes_grouped_by_document() {
        let path = temp_path("strokes");
        let mut store = StrokeStore::default();
        store.replace(Path::new("/books/a.pdf"), &[stroke(0), stroke(2)]);
        store.replace(Path::new("/books/b.pdf"), &[stroke(1)]);
        store.save(&path).expect("save strokes");

        let loaded = StrokeStore::load(&path);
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
    fn replace_filters_short_or_malformed_strokes() {
        let path = temp_path("strokes-bad");
        fs::write(
            &path,
            "0\tred\t0.006\t0.1,0.2;0.3,0.4\t/books/a.pdf\n1\tbad\t0.006\t0.1,0.2;0.3,0.4\t/books/a.pdf\n1\tblue\t0.006\t0.1,0.2\t/books/a.pdf\n",
        )
        .expect("write strokes");
        let mut store = StrokeStore::load(&path);
        assert_eq!(store.get(Path::new("/books/a.pdf")), vec![stroke(0)]);
        store.replace(Path::new("/books/a.pdf"), &[]);
        assert!(store.get(Path::new("/books/a.pdf")).is_empty());
        let _ = fs::remove_file(path);
    }
}

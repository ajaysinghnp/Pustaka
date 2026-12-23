//! Send a PDF file to the system printer.
//!
//! Uses the OS spooler command for the current platform (CUPS `lp` on
//! macOS/Linux, PowerShell's print verb on Windows) so the job goes to the
//! user's default printer with system defaults. The desktop app owns the
//! cross-OS print preview and page-range dialog, so no native toolkit crate is
//! required here. Returns a user-facing status message on success.

use std::path::Path;
use std::process::Command;

/// Options for a print job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrintOptions {
    /// Inclusive 1-based page range. `None` prints the whole document.
    pub page_range: Option<(u32, u32)>,
}

/// Print the PDF at `path` (whole document) via the system spooler.
pub fn print_pdf_file(path: &Path) -> Result<String, String> {
    print_pdf_file_with_options(path, PrintOptions::default())
}

/// Print the PDF at `path` using the given options via the system spooler.
pub fn print_pdf_file_with_options(path: &Path, options: PrintOptions) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!(
            "No readable PDF file to print ({}).",
            path.display()
        ));
    }
    if let Some((first, last)) = options.page_range {
        if first == 0 || last < first {
            return Err(format!("Invalid print page range ({first}-{last})."));
        }
    }
    print_pdf_file_inner(path, options)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn print_pdf_file_inner(path: &Path, options: PrintOptions) -> Result<String, String> {
    let mut command = Command::new("lp");
    if let Some((first, last)) = options.page_range {
        let ranges = if first == last {
            first.to_string()
        } else {
            format!("{first}-{last}")
        };
        command.args(["-o", &format!("page-ranges={ranges}")]);
    }
    command.arg(path);
    match command.output() {
        Ok(output) if output.status.success() => Ok(match options.page_range {
            Some((first, last)) if first == last => format!(
                "Sent page {first} to the default printer via CUPS (lp). Choose another printer with your system tools if needed."
            ),
            Some((first, last)) => format!(
                "Sent pages {first}-{last} to the default printer via CUPS (lp). Choose another printer with your system tools if needed."
            ),
            None => "Sent to the default printer via CUPS (lp). Choose another printer with your system tools if needed."
                .to_string(),
        }),
        Ok(output) => Err(format!(
            "Printing failed (lp): {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Err(format!(
            "Could not run the system print command (lp): {error}. Install CUPS to enable printing."
        )),
    }
}

#[cfg(target_os = "windows")]
fn print_pdf_file_inner(path: &Path, options: PrintOptions) -> Result<String, String> {
    if let Some((first, last)) = options.page_range {
        return Err(format!(
            "Page-range printing ({first}-{last}) is not supported by the Windows print verb yet. Choose All pages."
        ));
    }
    let quoted = path.display().to_string().replace('\'', "''");
    match Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("Start-Process -FilePath '{quoted}' -Verb Print"),
        ])
        .output()
    {
        Ok(output) if output.status.success() => {
            Ok("Sent to the default printer via Windows print verb.".to_string())
        }
        Ok(output) => Err(format!(
            "Printing failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Err(format!("Could not start PowerShell to print: {error}")),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn print_pdf_file_inner(_path: &Path, _options: PrintOptions) -> Result<String, String> {
    Err("Printing is not supported on this platform yet.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_pdf() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "pustaka-print-test-{}-{nanos}.pdf",
            std::process::id()
        ));
        std::fs::write(&path, b"%PDF-1.4\n").expect("write temp pdf");
        path
    }

    #[test]
    fn rejects_missing_file() {
        let missing = std::env::temp_dir().join("pustaka-print-missing-file.pdf");
        let error = print_pdf_file_with_options(&missing, PrintOptions::default())
            .expect_err("missing file should fail");
        assert!(error.contains("No readable PDF file"));
    }

    #[test]
    fn rejects_invalid_page_ranges_before_spooling() {
        let path = temp_pdf();
        for range in [(0, 1), (3, 2)] {
            let error = print_pdf_file_with_options(
                &path,
                PrintOptions {
                    page_range: Some(range),
                },
            )
            .expect_err("invalid range should fail");
            assert!(error.contains("Invalid print page range"));
        }
        let _ = std::fs::remove_file(path);
    }
}

//! Send a PDF file to the system printer.
//!
//! Uses the OS spooler command for the current platform (CUPS `lp` on
//! macOS/Linux, PowerShell's print verb on Windows) so the job goes to the
//! user's default printer with system defaults. Returns a user-facing
//! status message on success.

use std::path::Path;
use std::process::Command;

/// Print the PDF at `path` (whole document) via the system spooler.
pub fn print_pdf_file(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!(
            "No readable PDF file to print ({}).",
            path.display()
        ));
    }
    print_pdf_file_inner(path)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn print_pdf_file_inner(path: &Path) -> Result<String, String> {
    match Command::new("lp").arg(path).output() {
        Ok(output) if output.status.success() => Ok(
            "Sent to the default printer via CUPS (lp). Choose another printer with your system tools if needed."
                .to_string(),
        ),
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
fn print_pdf_file_inner(path: &Path) -> Result<String, String> {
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
            Ok("Sent to the default printer (system print dialog may appear).".to_string())
        }
        Ok(output) => Err(format!(
            "Printing failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Err(format!("Could not start PowerShell to print: {error}")),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn print_pdf_file_inner(_path: &Path) -> Result<String, String> {
    Err("Printing is not supported on this platform yet.".to_string())
}

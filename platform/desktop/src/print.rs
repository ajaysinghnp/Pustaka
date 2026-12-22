//! Send a PDF file to the system printer.
//!
//! macOS shows the native print panel (PDFKit + `NSPrintOperation`).
//! Windows uses PowerShell's print verb and Linux uses the CUPS `lp`
//! spooler. Returns a user-facing status message.

use std::path::Path;
#[cfg(not(target_os = "macos"))]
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

#[cfg(target_os = "macos")]
fn print_pdf_file_inner(path: &Path) -> Result<String, String> {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::NSPrintInfo;
    use objc2_foundation::{NSString, NSURL};
    use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

    let Some(mtm) = MainThreadMarker::new() else {
        return Err("Printing must be started from the main thread.".to_string());
    };
    let path_string = NSString::from_str(&path.to_string_lossy());
    let url = NSURL::fileURLWithPath(&path_string);
    let document = unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }
        .ok_or_else(|| "Could not read the PDF file for printing.".to_string())?;
    let print_info = NSPrintInfo::sharedPrintInfo();
    let operation = unsafe {
        document.printOperationForPrintInfo_scalingMode_autoRotate(
            Some(&print_info),
            PDFPrintScalingMode::PageScaleNone,
            true,
            mtm,
        )
    }
    .ok_or_else(|| "Could not create the print operation.".to_string())?;
    operation.setShowsPrintPanel(true);
    operation.setShowsProgressPanel(true);
    if operation.runOperation() {
        Ok("Sent to the printer from the system print dialog.".to_string())
    } else {
        Ok("Print canceled.".to_string())
    }
}

#[cfg(target_os = "linux")]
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

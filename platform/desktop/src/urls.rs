//! Open external hyperlinks with the operating system's default handler.
//!
//! PDF link annotations are untrusted input, so only web/mail URIs are
//! accepted and local launch actions are never forwarded to a shell.

use std::process::{Command, Stdio};

/// Validate and normalize a link URI for opening outside the app.
///
/// Accepts `http:`, `https:`, and `mailto:` URIs and bare hostnames such as
/// `www.example.com` (normalized to `https://`). Everything else, including
/// `file:`, `javascript:`, and Windows path-like strings, is rejected.
pub fn normalize_external_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }

    if let Some(colon) = trimmed.find(':') {
        let before = &trimmed[..colon];
        let looks_like_scheme = !before.is_empty()
            && !before.contains(['/', '\\', '?', '#'])
            && before
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'));
        if looks_like_scheme {
            let scheme = before.to_ascii_lowercase();
            let rest = &trimmed[colon + 1..];
            return match scheme.as_str() {
                "http" | "https" => {
                    let authority = rest.strip_prefix("//")?;
                    let host = authority.split(['/', '?', '#']).next().unwrap_or_default();
                    (!host.is_empty()).then(|| trimmed.to_string())
                }
                "mailto" => (!rest.is_empty()).then(|| trimmed.to_string()),
                _ => None,
            };
        }
    }

    // Bare web address: require a dot in the host part so arbitrary command
    // words (or local filenames) are not turned into URLs.
    let host = trimmed
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim();
    if host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains(char::is_whitespace)
    {
        Some(format!("https://{trimmed}"))
    } else {
        None
    }
}

/// Open an external URI with the default OS handler. Returns the normalized
/// URL on success or a user-facing error message.
pub fn open_external_url(raw: &str) -> Result<String, String> {
    let url = normalize_external_url(raw)
        .ok_or_else(|| format!("Unsupported or unsafe link: {}", raw.trim()))?;

    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        command.arg(&url);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("rundll32.exe");
        command.args(["url.dll,FileProtocolHandler"]).arg(&url);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(&url);
        command
    };

    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("Could not open the system browser: {error}"))?;
    if status.success() {
        Ok(url)
    } else {
        Err(format!("The system browser could not open {url}"))
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_external_url;

    #[test]
    fn accepts_web_and_mail_links() {
        assert_eq!(
            normalize_external_url(" https://example.com/a?b=1 ").as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(
            normalize_external_url("http://example.com").as_deref(),
            Some("http://example.com")
        );
        assert_eq!(
            normalize_external_url("mailto:reader@example.com").as_deref(),
            Some("mailto:reader@example.com")
        );
        assert_eq!(
            normalize_external_url("www.example.com/docs").as_deref(),
            Some("https://www.example.com/docs")
        );
    }

    #[test]
    fn rejects_unsafe_or_unknown_links() {
        assert!(normalize_external_url("").is_none());
        assert!(normalize_external_url("   ").is_none());
        assert!(normalize_external_url("file:///etc/passwd").is_none());
        assert!(normalize_external_url("javascript:alert(1)").is_none());
        assert!(normalize_external_url("C:\\Windows\\System32").is_none());
        assert!(normalize_external_url("not a link").is_none());
        assert!(normalize_external_url("https://example.com/\nboom").is_none());
        assert!(normalize_external_url("https://example.com/a b").is_none());
        assert!(normalize_external_url("http:").is_none());
        assert!(normalize_external_url("https://").is_none());
        assert!(normalize_external_url("mailto:").is_none());
    }
}

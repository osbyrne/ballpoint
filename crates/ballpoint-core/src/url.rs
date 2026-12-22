//! URL and local path parsing for Ballpoint tabs.

use std::path::PathBuf;
use thiserror::Error;

/// A resolved navigation target in Ballpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BallpointUrl {
    /// Built-in empty / launcher tab.
    NewTab,
    /// A local `.wasm` file path (from a raw path or `file://` URL).
    LocalFile(PathBuf),
    /// A content-addressed BLAKE3 hash already present in the local store.
    ContentHash(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlError {
    #[error("unsupported URL scheme `{0}`; v0.1 supports local paths, file://, blake3:, and ballpoint://newtab")]
    UnsupportedScheme(String),
    #[error("invalid blake3 hash `{0}`: expected 64 lowercase hex characters")]
    InvalidBlake3Hash(String),
    #[error("invalid file:// URL: missing path")]
    EmptyFileUrl,
}

impl BallpointUrl {
    /// Parse user input from the URL bar into a navigation target.
    pub fn parse(raw: &str) -> Result<Self, UrlError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("ballpoint://newtab") || trimmed.eq_ignore_ascii_case("about:blank") {
            return Ok(Self::NewTab);
        }

        if let Some(rest) = trimmed.strip_prefix("blake3:") {
            let hash = rest.trim().to_ascii_lowercase();
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(UrlError::InvalidBlake3Hash(rest.trim().to_string()));
            }
            return Ok(Self::ContentHash(hash));
        }

        if let Some(rest) = trimmed.strip_prefix("file://") {
            let path_str = rest.strip_prefix("localhost").unwrap_or(rest);
            let decoded = percent_decode(path_str);
            if decoded.is_empty() {
                return Err(UrlError::EmptyFileUrl);
            }
            return Ok(Self::LocalFile(expand_tilde(&decoded)));
        }

        if let Some((scheme, _)) = trimmed.split_once("://") {
            if !scheme.is_empty() && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.') {
                return Err(UrlError::UnsupportedScheme(scheme.to_string()));
            }
        }

        Ok(Self::LocalFile(expand_tilde(trimmed)))
    }

    /// Canonical display string for the URL bar.
    pub fn display_string(&self) -> String {
        match self {
            Self::NewTab => "ballpoint://newtab".to_string(),
            Self::LocalFile(path) => path.display().to_string(),
            Self::ContentHash(hash) => format!("blake3:{hash}"),
        }
    }

    /// Short default tab title derived from the target.
    pub fn default_title(&self) -> String {
        match self {
            Self::NewTab => "New Tab".to_string(),
            Self::LocalFile(path) => path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("local.wasm")
                .to_string(),
            Self::ContentHash(hash) => format!("blake3:{}", &hash[..12.min(hash.len())]),
        }
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    } else if path == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(path)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_newtab_and_local_paths() {
        assert_eq!(BallpointUrl::parse("").unwrap(), BallpointUrl::NewTab);
        assert_eq!(
            BallpointUrl::parse("ballpoint://newtab").unwrap(),
            BallpointUrl::NewTab
        );
        assert_eq!(
            BallpointUrl::parse("/tmp/hello.wasm").unwrap(),
            BallpointUrl::LocalFile(PathBuf::from("/tmp/hello.wasm"))
        );
        assert_eq!(
            BallpointUrl::parse("file:///tmp/my%20app.wasm").unwrap(),
            BallpointUrl::LocalFile(PathBuf::from("/tmp/my app.wasm"))
        );
    }

    #[test]
    fn parses_blake3_and_rejects_http_for_now() {
        let valid = "a".repeat(64);
        assert_eq!(
            BallpointUrl::parse(&format!("blake3:{valid}")).unwrap(),
            BallpointUrl::ContentHash(valid)
        );
        assert!(matches!(
            BallpointUrl::parse("blake3:short"),
            Err(UrlError::InvalidBlake3Hash(_))
        ));
        assert!(matches!(
            BallpointUrl::parse("https://example.com/app.wasm"),
            Err(UrlError::UnsupportedScheme(_))
        ));
    }
}

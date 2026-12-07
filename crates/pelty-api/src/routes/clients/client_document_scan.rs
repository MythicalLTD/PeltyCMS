//! Stub malware-scan hook for client documents. Until ticket-style scan settings
//! are shared here, uploads are stored as `skipped` (same as legacy rows).
use pelty_database::client_documents::{SCAN_CLEAN, SCAN_SKIPPED};

/// Scan uploaded bytes; returns a `scan_status` value for persistence.
pub fn stub_status(_filename: &str, _content_type: &str, _data: &[u8]) -> &'static str {
    // Future: call shared webhook/command scanner when client-document scan is configured.
    SCAN_SKIPPED
}

pub fn normalize_status(raw: &str) -> &'static str {
    match raw {
        SCAN_CLEAN | SCAN_SKIPPED => raw,
        _ => SCAN_SKIPPED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_defaults_to_skipped() {
        assert_eq!(stub_status("a.pdf", "application/pdf", b"%PDF"), SCAN_SKIPPED);
        assert_eq!(normalize_status("clean"), SCAN_CLEAN);
        assert_eq!(normalize_status("weird"), SCAN_SKIPPED);
    }
}
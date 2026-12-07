//! WHMCS-style ticket attachment malware-scan hook (webhook and/or local command).
//!
//! When scanning is disabled, uploads are stored as `skipped`. When enabled:
//! - webhook (if set) receives a POST of the raw bytes with metadata headers;
//! - otherwise a local command runs against a temp file (`{file}` or trailing path);
//! - confirmed infection rejects the upload; scanner errors mark `unscanned`.
use pelty_database::general_settings::Support;
use pelty_database::ticket_attachments::{SCAN_CLEAN, SCAN_SKIPPED, SCAN_UNSCANNED};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::Command;
use tracing::warn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanOutcome {
    Skipped,
    Clean,
    Unscanned,
    Infected,
}

impl ScanOutcome {
    pub fn as_status(self) -> Option<&'static str> {
        match self {
            Self::Skipped => Some(SCAN_SKIPPED),
            Self::Clean => Some(SCAN_CLEAN),
            Self::Unscanned => Some(SCAN_UNSCANNED),
            Self::Infected => None,
        }
    }
}

/// Scan `data` using the support settings. Fail-open on scanner errors (`Unscanned`);
/// fail-closed only when the scanner reports infection.
pub async fn scan(
    support: &Support,
    filename: &str,
    content_type: &str,
    data: &[u8],
) -> ScanOutcome {
    if !support.attachment_scan_enabled {
        return ScanOutcome::Skipped;
    }
    let webhook = support.attachment_scan_webhook.trim();
    let command = support.attachment_scan_command.trim();
    if webhook.is_empty() && command.is_empty() {
        return ScanOutcome::Unscanned;
    }
    if !webhook.is_empty() {
        return scan_webhook(webhook, filename, content_type, data).await;
    }
    scan_command(command, filename, data).await
}

async fn scan_webhook(url: &str, filename: &str, content_type: &str, data: &[u8]) -> ScanOutcome {
    let sha = hex::encode(Sha256::digest(data));
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            warn!(error = %e, "attachment scan client build failed");
            return ScanOutcome::Unscanned;
        }
    };
    let resp = match client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
        .header("x-pelty-filename", filename)
        .header("x-pelty-content-type", content_type)
        .header("x-pelty-sha256", &sha)
        .header("x-pelty-size", data.len().to_string())
        .body(data.to_vec())
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            warn!(error = %e, "attachment scan webhook failed");
            return ScanOutcome::Unscanned;
        }
    };
    let status = resp.status();
    if status.as_u16() == 403 || status.as_u16() == 406 {
        return ScanOutcome::Infected;
    }
    if !status.is_success() {
        warn!(%status, "attachment scan webhook non-success");
        return ScanOutcome::Unscanned;
    }
    let body = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            warn!(error = %e, "attachment scan webhook body read failed");
            return ScanOutcome::Unscanned;
        }
    };
    parse_scan_body(&body)
}

fn parse_scan_body(body: &str) -> ScanOutcome {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return ScanOutcome::Clean;
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if let Some(s) = v
            .get("status")
            .or_else(|| v.get("result"))
            .and_then(|x| x.as_str())
        {
            return match s.to_ascii_lowercase().as_str() {
                "clean" | "ok" | "allow" | "allowed" => ScanOutcome::Clean,
                "infected" | "deny" | "denied" | "malware" | "virus" => ScanOutcome::Infected,
                _ => ScanOutcome::Unscanned,
            };
        }
        if let Some(infected) = v.get("infected").and_then(|x| x.as_bool()) {
            return if infected {
                ScanOutcome::Infected
            } else {
                ScanOutcome::Clean
            };
        }
        if let Some(ok) = v
            .get("ok")
            .or_else(|| v.get("allow"))
            .and_then(|x| x.as_bool())
        {
            return if ok {
                ScanOutcome::Clean
            } else {
                ScanOutcome::Infected
            };
        }
        return ScanOutcome::Unscanned;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "clean" | "ok" | "allow" => ScanOutcome::Clean,
        "infected" | "deny" | "malware" | "virus" => ScanOutcome::Infected,
        _ => ScanOutcome::Unscanned,
    }
}

async fn scan_command(command: &str, filename: &str, data: &[u8]) -> ScanOutcome {
    let cmd = command.to_string();
    let name = filename.to_string();
    let bytes = data.to_vec();
    match tokio::task::spawn_blocking(move || run_command(&cmd, &name, &bytes)).await {
        Ok(outcome) => outcome,
        Err(e) => {
            warn!(error = %e, "attachment scan command join failed");
            ScanOutcome::Unscanned
        }
    }
}

fn run_command(command: &str, filename: &str, data: &[u8]) -> ScanOutcome {
    let parts: Vec<&str> = command.split_whitespace().collect();
    if parts.is_empty() {
        return ScanOutcome::Unscanned;
    }
    let dir = std::env::temp_dir();
    let safe: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let path = dir.join(format!(
        "pelty-att-scan-{}-{}",
        std::process::id(),
        if safe.is_empty() { "file" } else { &safe }
    ));
    let outcome = (|| {
        {
            let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
            f.write_all(data).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
        }
        let path_str = path.to_string_lossy();
        let mut argv: Vec<String> = Vec::with_capacity(parts.len() + 1);
        let mut saw_file = false;
        for p in &parts {
            if *p == "{file}" {
                argv.push(path_str.to_string());
                saw_file = true;
            } else {
                argv.push((*p).to_string());
            }
        }
        if !saw_file {
            argv.push(path_str.to_string());
        }
        let mut c = Command::new(&argv[0]);
        if argv.len() > 1 {
            c.args(&argv[1..]);
        }
        let status = c.status().map_err(|e| e.to_string())?;
        // clamscan: 0 = clean, 1 = infected; other = error
        Ok::<ScanOutcome, String>(match status.code() {
            Some(0) => ScanOutcome::Clean,
            Some(1) => ScanOutcome::Infected,
            _ => ScanOutcome::Unscanned,
        })
    })();
    let _ = std::fs::remove_file(&path);
    match outcome {
        Ok(o) => o,
        Err(e) => {
            warn!(error = %e, "attachment scan command failed");
            ScanOutcome::Unscanned
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_statuses() {
        assert_eq!(parse_scan_body(""), ScanOutcome::Clean);
        assert_eq!(parse_scan_body("clean"), ScanOutcome::Clean);
        assert_eq!(parse_scan_body("infected"), ScanOutcome::Infected);
        assert_eq!(parse_scan_body(r#"{"status":"clean"}"#), ScanOutcome::Clean);
        assert_eq!(
            parse_scan_body(r#"{"result":"malware"}"#),
            ScanOutcome::Infected
        );
        assert_eq!(parse_scan_body(r#"{"ok":false}"#), ScanOutcome::Infected);
        assert_eq!(parse_scan_body(r#"{"infected":false}"#), ScanOutcome::Clean);
        assert_eq!(parse_scan_body("weird"), ScanOutcome::Unscanned);
    }
}

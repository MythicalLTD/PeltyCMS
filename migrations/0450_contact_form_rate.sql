-- Contact form rate-limit helpers (WHMCS-parity honeypot / throttle polish).
-- Speeds up hourly per-IP and per-email counts on public submissions.
CREATE INDEX IF NOT EXISTS contact_messages_ip_created_idx
    ON contact_messages (ip, created_at DESC);
CREATE INDEX IF NOT EXISTS contact_messages_email_created_idx
    ON contact_messages (lower(email), created_at DESC);

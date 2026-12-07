-- Contact form rate-limit helpers (WHMCS-parity honeypot / throttle polish).
-- Speeds up hourly per-IP and per-email counts on public submissions.
CREATE INDEX IF NOT EXISTS contact_messages_ip_created_idx
    ON contact_messages (ip, created_at DESC);
CREATE INDEX IF NOT EXISTS contact_messages_email_created_idx
    ON contact_messages (lower(email), created_at DESC);

-- Singleton counters for honeypot discards and rate-limit hits (admin inbox metrics).
CREATE TABLE IF NOT EXISTS contact_form_metrics (
    id smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    honeypot_discards bigint NOT NULL DEFAULT 0,
    rate_limited bigint NOT NULL DEFAULT 0,
    updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO contact_form_metrics (id) VALUES (1) ON CONFLICT (id) DO NOTHING;

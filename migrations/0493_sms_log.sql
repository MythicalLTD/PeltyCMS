-- WHMCS-style SMS message log for billing alert texts (invoice due / suspend).
CREATE TABLE sms_log (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID REFERENCES users(id) ON DELETE SET NULL,
    recipient   TEXT NOT NULL,
    template    TEXT NOT NULL,
    locale      TEXT NOT NULL,
    body_text   TEXT NOT NULL,
    status      TEXT NOT NULL CHECK (status IN ('sent', 'failed')),
    error       TEXT,
    provider    TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX sms_log_user_idx ON sms_log (user_id, created_at DESC);
CREATE INDEX sms_log_created_idx ON sms_log (created_at DESC);
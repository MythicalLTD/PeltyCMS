-- Password max-age expiry reminder emails (WHMCS-style notice before / at expiry).
-- Claims are keyed to password_changed_at so a new password starts a fresh cycle.
CREATE TABLE IF NOT EXISTS password_expiry_reminders (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    for_changed_at TIMESTAMPTZ NOT NULL,
    days_before INT NOT NULL,
    sent_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, for_changed_at, days_before)
);

CREATE INDEX IF NOT EXISTS password_expiry_reminders_sent
    ON password_expiry_reminders (sent_at);

-- Schedule is independent of security.policy.password_max_age_days (which still
-- gates staff admin access). Reminders only fire when max age is set.
INSERT INTO system_settings (key, value) VALUES (
    'security.password_expiry_reminders',
    '{"enabled": true, "days_before": [14, 7, 1], "remind_at_expiry": true, "include_staff": true, "include_clients": true}'::jsonb
) ON CONFLICT (key) DO NOTHING;

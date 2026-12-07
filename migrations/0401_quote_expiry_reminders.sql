-- Quote expiry reminders (one mail per quote and threshold before valid_until).
CREATE TABLE quote_expiry_reminders (
    quote_id UUID NOT NULL REFERENCES quotes(id) ON DELETE CASCADE,
    days      INT NOT NULL,
    sent_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (quote_id, days)
);
INSERT INTO system_settings (key, value) VALUES
  ('billing.quote_expiry_reminders', '{"enabled": false, "days_before": [3]}')
ON CONFLICT (key) DO NOTHING;

-- Quote expiry reminders (WHMCS-style first/second/third days before valid_until).
-- One mail claim per quote and threshold. Leave 0401 free for the parallel base PR.
CREATE TABLE IF NOT EXISTS quote_expiry_reminders (
    quote_id UUID NOT NULL REFERENCES quotes(id) ON DELETE CASCADE,
    days      INT NOT NULL,
    sent_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (quote_id, days)
);

INSERT INTO system_settings (key, value) VALUES
  ('billing.quote_expiry_reminders',
   '{"enabled": false, "days_before": [1, 3, 7], "first_notice_days": 7, "second_notice_days": 3, "third_notice_days": 1}')
ON CONFLICT (key) DO NOTHING;

-- Rematerialize legacy days_before-only settings into first/second/third notices
-- (largest days-before = first notice, matching WHMCS schedule order).
WITH expanded AS (
    SELECT
        key,
        value,
        ARRAY(
            SELECT DISTINCT d
            FROM (
                SELECT (t.d)::int AS d
                FROM jsonb_array_elements_text(value->'days_before') AS t(d)
                WHERE t.d ~ '^[0-9]+$'
            ) x
            WHERE d BETWEEN 1 AND 60
            ORDER BY d DESC
        ) AS days
    FROM system_settings
    WHERE key = 'billing.quote_expiry_reminders'
      AND value ? 'days_before'
      AND NOT (value ? 'first_notice_days')
)
UPDATE system_settings s
SET
    value = jsonb_set(
        jsonb_set(
            jsonb_set(
                jsonb_set(
                    e.value,
                    '{first_notice_days}',
                    to_jsonb(COALESCE(e.days[1], 0)),
                    true
                ),
                '{second_notice_days}',
                to_jsonb(COALESCE(e.days[2], 0)),
                true
            ),
            '{third_notice_days}',
            to_jsonb(COALESCE(e.days[3], 0)),
            true
        ),
        '{days_before}',
        (
            SELECT COALESCE(jsonb_agg(d ORDER BY d), '[]'::jsonb)
            FROM unnest(e.days) AS d
            WHERE d > 0
        ),
        true
    ),
    updated_at = now()
FROM expanded e
WHERE s.key = e.key;

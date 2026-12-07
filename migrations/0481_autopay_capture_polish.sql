-- Auto CC capture polish (0479+ band): WHMCS last_capture_attempt parity and
-- autopay worker batch / timeout defaults on billing.autopay settings.
ALTER TABLE invoices
    ADD COLUMN IF NOT EXISTS last_capture_attempt_at TIMESTAMPTZ;

UPDATE invoices i
SET last_capture_attempt_at = sub.last_at
FROM (
    SELECT invoice_id, max(created_at) AS last_at
    FROM autopay_attempts
    GROUP BY invoice_id
) sub
WHERE i.id = sub.invoice_id
  AND i.last_capture_attempt_at IS NULL;

CREATE INDEX IF NOT EXISTS invoices_last_capture_idx
    ON invoices (last_capture_attempt_at DESC)
    WHERE last_capture_attempt_at IS NOT NULL;

UPDATE system_settings
SET
    value = jsonb_set(
        jsonb_set(
            value,
            '{max_per_run}',
            to_jsonb(COALESCE((value->>'max_per_run')::int, 500)),
            true
        ),
        '{processing_timeout_minutes}',
        to_jsonb(COALESCE((value->>'processing_timeout_minutes')::int, 30)),
        true
    ),
    updated_at = now()
WHERE key = 'billing.autopay';
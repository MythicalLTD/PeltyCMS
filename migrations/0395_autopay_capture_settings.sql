-- Expand billing.autopay with WHMCS Payment Capture fields while keeping
-- existing retry_days schedules intact (leave 0373–0394 free for parallel work).
WITH expanded AS (
    SELECT
        key,
        value,
        ARRAY(
            SELECT DISTINCT d
            FROM (
                SELECT (t.d)::int AS d
                FROM jsonb_array_elements_text(COALESCE(value->'retry_days', '[]'::jsonb)) AS t(d)
                WHERE t.d ~ '^-?[0-9]+$'
            ) x
            WHERE d BETWEEN -30 AND 90
            ORDER BY d
        ) AS days
    FROM system_settings
    WHERE key = 'billing.autopay'
      AND value ? 'retry_days'
      AND NOT (value ? 'process_days_before_due')
)
UPDATE system_settings s
SET
    value = jsonb_set(
        jsonb_set(
            jsonb_set(
                jsonb_set(
                    e.value,
                    '{process_days_before_due}',
                    to_jsonb(GREATEST(0, -COALESCE(e.days[1], 0))),
                    true
                ),
                '{attempt_only_once}',
                to_jsonb(COALESCE(array_length(e.days, 1), 0) = 1),
                true
            ),
            '{retry_every_week_for}',
            to_jsonb(
                CASE
                    WHEN COALESCE(array_length(e.days, 1), 0) >= 2
                     AND (
                        SELECT bool_and(e.days[i] = e.days[1] + 7 * (i - 1))
                        FROM generate_series(1, array_length(e.days, 1)) AS i
                     )
                    THEN array_length(e.days, 1) - 1
                    ELSE 0
                END
            ),
            true
        ),
        '{cc_expiry_notice_day}',
        '0'::jsonb,
        true
    ),
    updated_at = now()
FROM expanded e
WHERE s.key = e.key;

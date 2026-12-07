-- Rematerialize billing.overdue settings with WHMCS first/second/third
-- overdue notice days derived from sorted legacy reminder_days
-- Polish branch migration 0491 (parallel-safe numbering).
WITH expanded AS (
    SELECT
        key,
        value,
        ARRAY(
            SELECT DISTINCT d
            FROM (
                SELECT (t.d)::int AS d
                FROM jsonb_array_elements_text(value->'reminder_days') AS t(d)
                WHERE t.d ~ '^[0-9]+$'
            ) x
            WHERE d BETWEEN 1 AND 365
            ORDER BY d
        ) AS days
    FROM system_settings
    WHERE key = 'billing.overdue'
      AND value ? 'reminder_days'
      AND NOT (value ? 'first_overdue_days')
)
UPDATE system_settings s
SET
    value = jsonb_set(
        jsonb_set(
            jsonb_set(
                jsonb_set(
                    e.value,
                    '{first_overdue_days}',
                    to_jsonb(COALESCE(e.days[1], 0)),
                    true
                ),
                '{second_overdue_days}',
                to_jsonb(COALESCE(e.days[2], 0)),
                true
            ),
            '{third_overdue_days}',
            to_jsonb(COALESCE(e.days[3], 0)),
            true
        ),
        '{reminder_days}',
        to_jsonb(e.days[1:3]),
        true
    ),
    updated_at = now()
FROM expanded e
WHERE s.key = e.key;

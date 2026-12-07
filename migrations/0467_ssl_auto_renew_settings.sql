-- SSL product auto-renew defaults + faster expiry scans for ssl.daily / admin lists.

INSERT INTO system_settings (key, value)
VALUES (
    'system.ssl_renew',
    '{"reminders_enabled":true,"auto_renew_enabled":true,"renew_lead_days":14,"expiring_within_days":30}'::jsonb
)
ON CONFLICT (key) DO NOTHING;

CREATE INDEX IF NOT EXISTS services_ssl_reseller_valid_until_idx
    ON services ((NULLIF(trim(module_data->>'valid_until'), '')))
    WHERE status = 'active'
      AND module_data ? 'valid_until';
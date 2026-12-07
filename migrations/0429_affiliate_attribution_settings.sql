-- WHMCS-parity affiliate cookie duration and first/last-click attribution.
-- Default: 90 days + last-click (matches WHMCS AffiliateID cookie behaviour).
-- Leave 0373–0427 free for parallel overnight work.
INSERT INTO system_settings (key, value) VALUES (
    'affiliates.attribution',
    '{"cookie_days":90,"mode":"last_click"}'::jsonb
) ON CONFLICT (key) DO NOTHING;

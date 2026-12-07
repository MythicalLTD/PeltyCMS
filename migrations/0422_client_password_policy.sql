-- Separate client password policy (min length + complexity) from the staff
-- security.policy setting. Defaults match the previous shared password rules.
INSERT INTO system_settings (key, value) VALUES (
    'security.client_password_policy',
    '{"password_min_length":12,"require_upper":false,"require_lower":false,"require_digit":false,"require_symbol":false}'::jsonb
) ON CONFLICT (key) DO NOTHING;

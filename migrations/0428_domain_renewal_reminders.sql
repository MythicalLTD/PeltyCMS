-- Admin schedule for domain renewal reminder emails (WHMCS-style days-before-expiry).
-- Claim rows live in domain_reminders (0130); this only stores the schedule settings.
INSERT INTO system_settings (key, value) VALUES
  ('domains.renewal_reminders', '{"enabled": true, "days_before": [30, 14, 7]}')
ON CONFLICT (key) DO NOTHING;

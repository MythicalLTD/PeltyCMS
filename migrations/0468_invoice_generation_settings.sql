-- WHMCS-parity invoice generation (Admin → Jobs / Billing tools).
INSERT INTO system_settings (key, value) VALUES
  (
    'billing.invoice_generation',
    '{"days_before":7,"domain_days_before":14,"generate_services":true,"generate_domains":true,"continuous":true}'
  )
ON CONFLICT (key) DO NOTHING;
-- WHMCS-parity invoice PDF status watermarks (PAID / DRAFT / VOID / REFUNDED).
-- Custom branding.watermark still overrides; status stamps apply when it is empty.
INSERT INTO system_settings (key, value) VALUES (
    'billing.invoice_branding',
    '{"company_name":"","address":"","tax_id":"","footer":"","accent":"","watermark":"","status_watermarks":true}'
)
ON CONFLICT (key) DO NOTHING;

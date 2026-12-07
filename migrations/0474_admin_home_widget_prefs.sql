-- Backfill WHMCS-style admin home widgets on existing customized dashboards.
UPDATE admin_prefs
SET widgets = widgets || '["orders_today","overdue_invoices","open_tickets","expiring_domains"]'::jsonb,
    updated_at = now()
WHERE jsonb_array_length(widgets) > 0
  AND NOT (widgets @> '["orders_today"]'::jsonb);
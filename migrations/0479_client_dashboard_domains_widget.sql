-- Show the domains-expiring panel on existing installs that predate the widget.
UPDATE system_settings
SET
  value = jsonb_set(
    value,
    '{client_dashboard_widgets}',
    COALESCE(value->'client_dashboard_widgets', '[]'::jsonb) || '["domains"]'::jsonb,
    true
  ),
  updated_at = now()
WHERE key = 'site.config'
  AND jsonb_typeof(value->'client_dashboard_widgets') = 'array'
  AND jsonb_array_length(value->'client_dashboard_widgets') > 0
  AND NOT (value->'client_dashboard_widgets' ? 'domains');
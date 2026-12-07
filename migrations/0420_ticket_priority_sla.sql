-- WHMCS-style priority SLA targets: response/resolve hours per priority
-- plus optional overdue highlighting on the admin ticket list.
-- Stored in system_settings; syncing into ticket_sla_policies (department
-- NULL + priority) happens on save so the existing SLA engine applies them.
INSERT INTO system_settings (key, value) VALUES (
    'support.priority_sla',
    '{
      "highlight_overdue": false,
      "targets": [
        {"priority": "low", "response_hours": null, "resolve_hours": null},
        {"priority": "medium", "response_hours": null, "resolve_hours": null},
        {"priority": "high", "response_hours": null, "resolve_hours": null},
        {"priority": "urgent", "response_hours": null, "resolve_hours": null}
      ]
    }'::jsonb
) ON CONFLICT (key) DO NOTHING;

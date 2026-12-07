-- WHMCS-style module action buttons: faster per-action audit on service detail.
CREATE INDEX IF NOT EXISTS module_log_service_action_idx
    ON module_log (service_id, action, created_at DESC)
    WHERE service_id IS NOT NULL;
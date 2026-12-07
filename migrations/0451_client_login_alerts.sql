-- Per-user client login alerts (WHMCS parity): email/event when signing in
-- from a new IP. Opt-in by default; admin can force alerts for all clients
-- via security.policy.client_login_alerts.
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS login_alerts BOOLEAN NOT NULL DEFAULT false;

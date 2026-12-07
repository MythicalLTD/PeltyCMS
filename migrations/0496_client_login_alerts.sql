-- Per-user client login alerts (WHMCS parity): email/event when signing in
-- from a new IP. Opt-in by default; admin can force alerts for all clients
-- via security.policy.client_login_alerts.
-- user_login_ips claims the first sighting of an IP so concurrent logins
-- from the same new address only emit one alert.
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS login_alerts BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE IF NOT EXISTS user_login_ips (
    user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    ip TEXT NOT NULL,
    first_session_id UUID REFERENCES sessions (id) ON DELETE SET NULL,
    first_seen_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, ip)
);

-- Seed from existing sessions so known IPs are not re-alerted after upgrade.
INSERT INTO user_login_ips (user_id, ip, first_session_id, first_seen_at)
SELECT DISTINCT ON (user_id, ip) user_id, ip, id, created_at
FROM sessions
WHERE ip IS NOT NULL AND btrim(ip) <> ''
ORDER BY user_id, ip, created_at
ON CONFLICT DO NOTHING;

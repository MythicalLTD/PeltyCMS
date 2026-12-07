-- Keep the customer context on "Login as client" sessions so return-to-admin
-- can land on the same workspace and audits/status can surface the client id.
ALTER TABLE sessions
    ADD COLUMN IF NOT EXISTS impersonation_customer_id UUID REFERENCES customers(id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS sessions_impersonation_customer_idx
    ON sessions (impersonation_customer_id)
    WHERE impersonation_customer_id IS NOT NULL;

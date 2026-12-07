-- WHMCS-parity client login history: successful sign-ins with IP and user-agent.
CREATE TABLE client_login_history (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    ip          TEXT,
    user_agent  TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX client_login_history_customer_idx
    ON client_login_history (customer_id, created_at DESC, id DESC);
CREATE INDEX client_login_history_user_idx
    ON client_login_history (user_id, created_at DESC, id DESC);

-- Registrar EPP message poll/ack (RFC 5730 msgQ). Staff poll messages from
-- registrars that expose a queue (mock and EPP-capable addons); acknowledged
-- messages stay for audit until pruned.
CREATE TABLE IF NOT EXISTS domain_epp_messages (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    registrar TEXT NOT NULL,
    remote_id TEXT NOT NULL,
    msg TEXT NOT NULL,
    domain TEXT,
    code TEXT,
    q_date TEXT,
    queue_count INT,
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'acked')),
    polled_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    acked_at TIMESTAMPTZ,
    UNIQUE (registrar, remote_id)
);
CREATE INDEX IF NOT EXISTS domain_epp_messages_registrar_status
    ON domain_epp_messages (registrar, status, polled_at DESC);
CREATE INDEX IF NOT EXISTS domain_epp_messages_pending
    ON domain_epp_messages (polled_at DESC) WHERE status = 'pending';

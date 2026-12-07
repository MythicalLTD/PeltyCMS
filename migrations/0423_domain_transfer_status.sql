-- Registrar transfer progress (pending / completed / failed) for in-flight
-- inbound transfers. Polled from RegistrarModule::get_transfer_status and
-- shown on admin + client domain pages.
ALTER TABLE domains
    ADD COLUMN IF NOT EXISTS transfer_status TEXT
        CHECK (transfer_status IS NULL OR transfer_status IN ('pending', 'completed', 'failed')),
    ADD COLUMN IF NOT EXISTS transfer_status_detail TEXT,
    ADD COLUMN IF NOT EXISTS transfer_status_checked_at TIMESTAMPTZ;

-- Domains already mid-transfer get a pending transfer status for display/polling.
UPDATE domains
SET transfer_status = 'pending'
WHERE status = 'transferring' AND transfer_status IS NULL;

CREATE INDEX IF NOT EXISTS domains_transfer_status_pending
    ON domains (transfer_status_checked_at NULLS FIRST)
    WHERE status = 'transferring';

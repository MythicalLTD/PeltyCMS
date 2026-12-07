-- ICANN-style registrant contact verification: track whether failure to
-- confirm will suspend the name (registrar/registry signal) and when we last
-- pulled that status from a registrar that exposes it.
ALTER TABLE registrant_verifications
    ADD COLUMN IF NOT EXISTS pending_suspension BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS registrar_synced_at TIMESTAMPTZ;

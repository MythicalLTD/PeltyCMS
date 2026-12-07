-- Malware-scan status for client documents (WHMCS-style stub; wiring shares ticket scan settings later).
-- skipped   = scan not run / disabled
-- clean     = accepted by scanner hook
-- unscanned = scan enabled but inconclusive (client downloads blocked until staff review)
ALTER TABLE client_documents
    ADD COLUMN IF NOT EXISTS scan_status TEXT NOT NULL DEFAULT 'skipped'
        CHECK (scan_status IN ('skipped', 'clean', 'unscanned'));
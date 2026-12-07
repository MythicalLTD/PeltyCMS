-- WHMCS-style ticket attachment malware-scan status.
-- skipped  = scanning disabled (or legacy rows)
-- clean    = scanner accepted the file
-- unscanned = scanning enabled but no definitive result (scanner missing/error)
ALTER TABLE ticket_attachments
    ADD COLUMN IF NOT EXISTS scan_status TEXT NOT NULL DEFAULT 'skipped'
        CHECK (scan_status IN ('skipped', 'clean', 'unscanned'));

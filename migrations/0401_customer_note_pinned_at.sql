-- WHMCS-parity: track when a client note was pinned so newly pinned notes
-- float above older sticky notes (sticky DESC, pinned_at DESC, created_at DESC).
ALTER TABLE customer_notes
    ADD COLUMN pinned_at TIMESTAMPTZ;

UPDATE customer_notes
SET pinned_at = created_at
WHERE sticky AND pinned_at IS NULL;

CREATE INDEX customer_notes_customer_pinned
    ON customer_notes (customer_id, sticky DESC, pinned_at DESC NULLS LAST, created_at DESC);

DROP INDEX IF EXISTS customer_notes_customer;

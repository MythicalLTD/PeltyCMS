-- WHMCS-parity audit filters: client via metadata.customer_id, staff actor lookups.
CREATE INDEX IF NOT EXISTS audit_logs_metadata_customer_idx
    ON audit_logs ((metadata->>'customer_id'))
    WHERE metadata ? 'customer_id';

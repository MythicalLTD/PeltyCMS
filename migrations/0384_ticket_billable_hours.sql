-- Ticket billable hours (WHMCS ticket time / Billable Items parity lite):
-- link logged time to invoices and store an optional hourly rate per entry.
ALTER TABLE ticket_time_entries
    ADD COLUMN hourly_rate NUMERIC(14,2) NOT NULL DEFAULT 0 CHECK (hourly_rate >= 0),
    ADD COLUMN invoice_id UUID REFERENCES invoices(id) ON DELETE SET NULL;

CREATE INDEX ticket_time_entries_invoice_idx ON ticket_time_entries (invoice_id)
    WHERE invoice_id IS NOT NULL;
CREATE INDEX ticket_time_entries_unbilled_idx ON ticket_time_entries (ticket_id)
    WHERE billable AND invoice_id IS NULL;

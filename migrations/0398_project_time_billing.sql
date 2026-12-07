-- Project time billing polish: optional per-entry hourly rate (0 = use the
-- project's rate when invoicing) plus indexes for billed / unbilled lookups.
ALTER TABLE project_time_entries
    ADD COLUMN hourly_rate NUMERIC(14,2) NOT NULL DEFAULT 0 CHECK (hourly_rate >= 0);

CREATE INDEX project_time_entries_invoice_idx ON project_time_entries (invoice_id)
    WHERE invoice_id IS NOT NULL;
CREATE INDEX project_time_entries_unbilled_idx ON project_time_entries (project_id)
    WHERE billable AND invoice_id IS NULL;

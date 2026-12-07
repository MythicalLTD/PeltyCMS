-- Canned/predefined replies polish (WHMCS parity): staff sort order, usage
-- counter, and updated_at for admin CRUD + ticket composer insert.
ALTER TABLE ticket_canned_replies
    ADD COLUMN sort_order INT NOT NULL DEFAULT 0,
    ADD COLUMN uses BIGINT NOT NULL DEFAULT 0 CHECK (uses >= 0),
    ADD COLUMN updated_at TIMESTAMPTZ NOT NULL DEFAULT now();

CREATE INDEX ticket_canned_replies_dept_sort_idx
    ON ticket_canned_replies (department_id, sort_order, category, title);

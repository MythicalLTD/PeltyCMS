-- Canned reply picker polish: hide inactive templates from the ticket composer
-- (macros already support is_active).
ALTER TABLE ticket_canned_replies
    ADD COLUMN is_active BOOLEAN NOT NULL DEFAULT true;

CREATE INDEX ticket_canned_replies_active_dept_idx
    ON ticket_canned_replies (department_id, is_active, sort_order, category, title);
-- WHMCS-style per-department auto-escalation for unanswered tickets:
-- timeout, target department and/or staff group (role), claimed once per ticket.
ALTER TABLE ticket_departments
    ADD COLUMN IF NOT EXISTS escalate_after_minutes INT
        CHECK (escalate_after_minutes IS NULL OR escalate_after_minutes > 0),
    ADD COLUMN IF NOT EXISTS escalate_to_department UUID
        REFERENCES ticket_departments(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS escalate_to_role UUID
        REFERENCES roles(id) ON DELETE SET NULL;

-- Escalation rules can also target a staff role (group) instead of one user.
ALTER TABLE ticket_escalation_rules
    ADD COLUMN IF NOT EXISTS assign_role UUID
        REFERENCES roles(id) ON DELETE SET NULL;

CREATE TABLE IF NOT EXISTS ticket_department_escalations (
    ticket_id          UUID PRIMARY KEY REFERENCES tickets(id) ON DELETE CASCADE,
    from_department_id UUID NOT NULL REFERENCES ticket_departments(id) ON DELETE CASCADE,
    to_department_id   UUID REFERENCES ticket_departments(id) ON DELETE SET NULL,
    to_role_id         UUID REFERENCES roles(id) ON DELETE SET NULL,
    assigned_to        UUID REFERENCES users(id) ON DELETE SET NULL,
    fired_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS ticket_department_escalations_from_idx
    ON ticket_department_escalations (from_department_id, fired_at DESC);

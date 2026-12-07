-- Optional staff follow-up reminders on tickets (WHMCS-style due-at
-- reminders). Separate from ticket SLA policies / priority hours.
CREATE TABLE ticket_followups (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticket_id    UUID NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
    due_at       TIMESTAMPTZ NOT NULL,
    assigned_to  UUID REFERENCES users(id) ON DELETE SET NULL,
    notes        TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 5000),
    status       TEXT NOT NULL DEFAULT 'pending'
                 CHECK (status IN ('pending', 'done', 'cancelled')),
    created_by   UUID REFERENCES users(id) ON DELETE SET NULL,
    completed_at TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ticket_followups_due
    ON ticket_followups (status, due_at)
    WHERE status = 'pending';
CREATE INDEX ticket_followups_ticket
    ON ticket_followups (ticket_id, due_at);
CREATE INDEX ticket_followups_assignee
    ON ticket_followups (assigned_to, due_at)
    WHERE status = 'pending' AND assigned_to IS NOT NULL;

-- Per-user dismissals for WHMCS-style client dashboard to-dos.
-- Kind + ref_id identify the checklist item (invoice/domain/ticket/user id).
CREATE TABLE client_todo_dismissals (
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind         TEXT NOT NULL
                 CHECK (kind IN ('unpaid_invoice', 'pending_domain', 'unverified_email', 'ticket_reply')),
    ref_id       UUID NOT NULL,
    dismissed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, kind, ref_id)
);
CREATE INDEX client_todo_dismissals_user ON client_todo_dismissals (user_id);

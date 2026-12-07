-- WHMCS-style CC recipients: free-form email addresses on a ticket that
-- receive reply notifications (staff public replies and client replies).
CREATE TABLE ticket_cc_recipients (
    ticket_id UUID NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
    email     CITEXT NOT NULL
              CHECK (length(email) BETWEEN 3 AND 254 AND position('@' in email) > 1),
    added_by  UUID REFERENCES users(id) ON DELETE SET NULL,
    added_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (ticket_id, email)
);
CREATE INDEX ticket_cc_recipients_email_idx ON ticket_cc_recipients (email);

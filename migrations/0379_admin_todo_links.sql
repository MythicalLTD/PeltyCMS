-- WHMCS-parity: link staff to-dos / follow-ups to a client and/or ticket.
ALTER TABLE admin_todos
    ADD COLUMN customer_id UUID REFERENCES customers(id) ON DELETE CASCADE,
    ADD COLUMN ticket_id UUID REFERENCES tickets(id) ON DELETE CASCADE;

CREATE INDEX admin_todos_customer_idx ON admin_todos (customer_id)
    WHERE customer_id IS NOT NULL;
CREATE INDEX admin_todos_ticket_idx ON admin_todos (ticket_id)
    WHERE ticket_id IS NOT NULL;

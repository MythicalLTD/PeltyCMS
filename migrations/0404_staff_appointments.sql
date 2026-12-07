-- Staff calendar appointments for support callbacks (date, client, optional ticket, notes).
CREATE TABLE staff_appointments (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    scheduled_on  DATE NOT NULL,
    customer_id   UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    ticket_id     UUID REFERENCES tickets(id) ON DELETE SET NULL,
    notes         TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 5000),
    created_by    UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX staff_appointments_day ON staff_appointments (scheduled_on, customer_id);
CREATE INDEX staff_appointments_customer ON staff_appointments (customer_id, scheduled_on);

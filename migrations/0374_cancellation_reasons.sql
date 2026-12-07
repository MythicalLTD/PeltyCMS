-- WHMCS-parity: predefined cancellation reasons and stored reason_id on requests.
CREATE TABLE cancellation_reasons (
    id             UUID PRIMARY KEY,
    label          TEXT NOT NULL CHECK (length(label) <= 200),
    requires_note  BOOLEAN NOT NULL DEFAULT false,
    sort_order     INT NOT NULL DEFAULT 0,
    enabled        BOOLEAN NOT NULL DEFAULT true,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE cancellation_requests
    ADD COLUMN reason_id UUID REFERENCES cancellation_reasons(id) ON DELETE SET NULL;

CREATE INDEX cancellation_requests_reason_idx ON cancellation_requests (reason_id) WHERE reason_id IS NOT NULL;

-- Sensible defaults; staff can rename, disable or add more in Admin → Cancellations.
INSERT INTO cancellation_reasons (id, label, requires_note, sort_order) VALUES
    ('a1000000-0000-4000-8000-000000000001', 'No longer needed', false, 10),
    ('a1000000-0000-4000-8000-000000000002', 'Too expensive', false, 20),
    ('a1000000-0000-4000-8000-000000000003', 'Switching provider', false, 30),
    ('a1000000-0000-4000-8000-000000000004', 'Technical problems', true, 40),
    ('a1000000-0000-4000-8000-000000000005', 'Other', true, 50);
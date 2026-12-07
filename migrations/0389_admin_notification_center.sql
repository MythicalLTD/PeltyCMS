-- WHMCS-style admin notification center: per-staff read state for the
-- activity feed of pending orders, tickets awaiting staff, and
-- cancellation requests. Items themselves stay in their source tables.
CREATE TABLE admin_notification_reads (
    user_id    UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('order', 'ticket', 'cancellation')),
    entity_id  UUID NOT NULL,
    read_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, kind, entity_id)
);
CREATE INDEX admin_notification_reads_user_idx
    ON admin_notification_reads (user_id, read_at DESC);

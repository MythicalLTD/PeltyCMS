-- Staff-visible order status transitions (WHMCS order history parity).
CREATE TABLE order_status_history (
    id          UUID PRIMARY KEY,
    order_id    UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    from_status TEXT CHECK (from_status IS NULL OR from_status IN ('pending','active','cancelled','fraud')),
    to_status   TEXT NOT NULL CHECK (to_status IN ('pending','active','cancelled','fraud')),
    actor_id    UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX order_status_history_order_idx ON order_status_history (order_id, created_at, id);

-- Backfill: order created (pending), then approved when known.
INSERT INTO order_status_history (id, order_id, from_status, to_status, actor_id, created_at)
SELECT gen_random_uuid(), o.id, NULL, 'pending', NULL, o.created_at
FROM orders o;

INSERT INTO order_status_history (id, order_id, from_status, to_status, actor_id, created_at)
SELECT gen_random_uuid(), o.id, 'pending', 'active', o.approved_by, o.approved_at
FROM orders o
WHERE o.status = 'active' AND o.approved_at IS NOT NULL;

-- Pending cancel / fraud (never approved).
INSERT INTO order_status_history (id, order_id, from_status, to_status, actor_id, created_at)
SELECT gen_random_uuid(), o.id, 'pending', o.status, NULL, o.created_at + interval '1 millisecond'
FROM orders o
WHERE o.status IN ('cancelled', 'fraud') AND o.approved_at IS NULL;

-- Refunded / closed after approval (active -> cancelled).
INSERT INTO order_status_history (id, order_id, from_status, to_status, actor_id, created_at)
SELECT gen_random_uuid(), o.id, 'active', 'cancelled', NULL, COALESCE(o.approved_at, o.created_at) + interval '1 millisecond'
FROM orders o
WHERE o.status = 'cancelled' AND o.approved_at IS NOT NULL;
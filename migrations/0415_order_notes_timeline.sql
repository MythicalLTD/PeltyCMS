-- WHMCS-parity staff notes timeline: deterministic chronological order.
-- Admin lists and the order detail page sort by created_at, then id.
DROP INDEX IF EXISTS order_notes_order_idx;
CREATE INDEX order_notes_timeline_idx
    ON order_notes (order_id, created_at ASC, id ASC);

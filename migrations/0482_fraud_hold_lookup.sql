-- Speed up per-order fraud hold lookups (review queue, manual override).
CREATE INDEX IF NOT EXISTS fraud_checks_order_undecided
  ON fraud_checks (order_id, created_at DESC)
  WHERE decision IS NULL;
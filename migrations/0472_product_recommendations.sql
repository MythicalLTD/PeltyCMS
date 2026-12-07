-- Product recommendations: faster per-product lists and admin tallies.
-- Ordering toggles (cross-sell max, hide owned) live in general_settings JSON.
CREATE INDEX IF NOT EXISTS product_recommendations_product_kind_idx
    ON product_recommendations (product_id, kind, position);
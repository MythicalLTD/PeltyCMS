-- Low-stock admin alerts for products with stock tracking (once per episode).
-- Leave 0373–0410 free for parallel overnight work.
CREATE TABLE product_stock_alerts (
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    qty_at_alert INTEGER NOT NULL,
    sent_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (product_id)
);
INSERT INTO system_settings (key, value) VALUES
  ('catalog.stock_alerts', '{"enabled": false, "threshold": 5}')
ON CONFLICT (key) DO NOTHING;

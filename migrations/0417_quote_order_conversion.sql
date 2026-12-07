-- Link accepted quotes to the order created on conversion.
-- Leave 0373–0410 free for parallel overnight work.
ALTER TABLE orders
    ADD COLUMN quote_id UUID REFERENCES quotes(id) ON DELETE SET NULL;
CREATE UNIQUE INDEX orders_quote_id_uidx ON orders (quote_id) WHERE quote_id IS NOT NULL;
CREATE INDEX orders_quote_id_idx ON orders (quote_id) WHERE quote_id IS NOT NULL;

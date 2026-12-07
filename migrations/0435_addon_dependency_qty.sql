-- WHMCS-parity: product addon parent dependency + min/max quantities at cart/order.
-- Leave 0373–0427 free for parallel overnight work.
--
-- qty_min / qty_max: Allow Multiple Quantities (0..=qty_max; qty_min>0 = required).
-- Parent product remains required via addon_products at quote/cart time.

ALTER TABLE addons
    ADD COLUMN qty_min INT NOT NULL DEFAULT 0
        CHECK (qty_min >= 0 AND qty_min <= 1000),
    ADD COLUMN qty_max INT NOT NULL DEFAULT 1
        CHECK (qty_max >= 1 AND qty_max <= 1000),
    ADD CONSTRAINT addons_qty_range CHECK (qty_min <= qty_max);

ALTER TABLE order_item_addons
    ADD COLUMN quantity INT NOT NULL DEFAULT 1
        CHECK (quantity >= 1 AND quantity <= 1000);

ALTER TABLE service_addons
    ADD COLUMN quantity INT NOT NULL DEFAULT 1
        CHECK (quantity >= 1 AND quantity <= 1000);

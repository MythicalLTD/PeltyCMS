-- Gift cards sold as store products: product settings, sealed code for the
-- buyer to re-open, and a link from the issued card back to the service.
CREATE TABLE gift_card_products (
    product_id  UUID PRIMARY KEY REFERENCES products(id) ON DELETE CASCADE,
    currency    CHAR(3) NOT NULL REFERENCES currencies(code),
    face_value  NUMERIC(19,4) NOT NULL CHECK (face_value > 0),
    -- NULL = no expiry; else days from issue.
    expiry_days INT CHECK (expiry_days IS NULL OR expiry_days BETWEEN 1 AND 3650),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE gift_cards
    ADD COLUMN product_id UUID REFERENCES products(id) ON DELETE SET NULL,
    ADD COLUMN service_id UUID UNIQUE REFERENCES services(id) ON DELETE SET NULL,
    ADD COLUMN issued_to UUID REFERENCES customers(id) ON DELETE SET NULL,
    ADD COLUMN code_sealed BYTEA;

CREATE INDEX gift_cards_issued_to_idx ON gift_cards (issued_to) WHERE issued_to IS NOT NULL;
CREATE INDEX gift_cards_product_idx ON gift_cards (product_id) WHERE product_id IS NOT NULL;

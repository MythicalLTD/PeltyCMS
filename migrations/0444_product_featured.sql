-- WHMCS-parity featured flag: pin products at the top of the storefront
-- and order forms. Parallel overnight work may occupy lower numbers.
ALTER TABLE products
    ADD COLUMN featured BOOLEAN NOT NULL DEFAULT false;
CREATE INDEX products_featured_idx ON products (featured) WHERE featured;

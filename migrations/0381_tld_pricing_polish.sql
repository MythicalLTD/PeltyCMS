-- WHMCS-parity TLD pricing polish: per-extension premium domain flag.
ALTER TABLE tld_pricing
    ADD COLUMN allow_premium BOOLEAN NOT NULL DEFAULT TRUE;

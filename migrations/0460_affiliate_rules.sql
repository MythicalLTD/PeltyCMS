-- Affiliate program rules (module `affiliate_rules`): hold period, minimum
-- payout (both read from the module settings) and a unique-click log so
-- affiliates see clicks next to sign-ups. IPs are stored hashed only.
CREATE TABLE affiliate_clicks (
    id           BIGSERIAL PRIMARY KEY,
    affiliate_id UUID NOT NULL REFERENCES affiliates(id) ON DELETE CASCADE,
    ip_hash      TEXT NOT NULL CHECK (length(ip_hash) <= 128),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX affiliate_clicks_aff_idx ON affiliate_clicks (affiliate_id, created_at DESC);
CREATE INDEX affiliate_clicks_dedupe_idx ON affiliate_clicks (affiliate_id, ip_hash, created_at DESC);

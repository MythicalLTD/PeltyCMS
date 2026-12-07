-- WHMCS-parity: store when grace and redemption periods end on each domain
-- so admin/client UIs can show deadlines without re-deriving TLD pricing.
ALTER TABLE domains
    ADD COLUMN IF NOT EXISTS grace_period_ends DATE,
    ADD COLUMN IF NOT EXISTS redemption_period_ends DATE;

-- Backfill lapsed domains from expiry + TLD grace/redemption days (30/30 default).
UPDATE domains d
SET grace_period_ends = d.expires_on + COALESCE((
        SELECT t.grace_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY t.currency LIMIT 1
    ), 30),
    redemption_period_ends = d.expires_on + COALESCE((
        SELECT t.grace_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY t.currency LIMIT 1
    ), 30) + COALESCE((
        SELECT t.redemption_days FROM tld_pricing t WHERE t.tld = d.tld ORDER BY t.currency LIMIT 1
    ), 30)
WHERE d.status IN ('grace', 'redemption', 'expired')
  AND d.expires_on IS NOT NULL
  AND (d.grace_period_ends IS NULL OR d.redemption_period_ends IS NULL);

CREATE INDEX IF NOT EXISTS domains_grace_period_ends ON domains (grace_period_ends)
    WHERE status = 'grace' AND grace_period_ends IS NOT NULL;
CREATE INDEX IF NOT EXISTS domains_redemption_period_ends ON domains (redemption_period_ends)
    WHERE status = 'redemption' AND redemption_period_ends IS NOT NULL;

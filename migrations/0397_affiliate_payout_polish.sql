-- Affiliate payout polish (WHMCS parity): allow an approved step between
-- request and paid, and seed the affiliates settings key (min_payout).
-- Numbers 0373–0396 are left for parallel workstreams.
ALTER TABLE affiliate_payouts DROP CONSTRAINT IF EXISTS affiliate_payouts_status_check;
ALTER TABLE affiliate_payouts ADD CONSTRAINT affiliate_payouts_status_check
  CHECK (status IN ('requested', 'approved', 'paid', 'rejected'));

INSERT INTO system_settings (key, value)
VALUES ('affiliates', '{"min_payout":"0"}'::jsonb)
ON CONFLICT (key) DO NOTHING;

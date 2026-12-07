-- Keep customers.marketing_opt_out (campaign / mass-mail / unsubscribe source of
-- truth) aligned with customer_email_prefs.marketing (account email preferences
-- and abandoned-cart recovery). WHMCS-style marketing consent is one flag.
UPDATE customers c
SET marketing_opt_out = true, updated_at = now()
FROM customer_email_prefs p
WHERE p.customer_id = c.id AND p.marketing = false AND c.marketing_opt_out = false;

INSERT INTO customer_email_prefs (customer_id, invoices, services, support, marketing)
SELECT c.id, true, true, true, false
FROM customers c
WHERE c.marketing_opt_out
ON CONFLICT (customer_id) DO UPDATE
SET marketing = false, updated_at = now()
WHERE customer_email_prefs.marketing IS DISTINCT FROM false;

-- Per-client Automatic Credit Use preference (WHMCS global setting is mirrored
-- in billing.add_funds.auto_apply_credit). Clients and staff can opt a customer
-- in so available credit is applied when invoices are created and when the
-- client starts payment, even if the global setting is off.
ALTER TABLE customers
    ADD COLUMN auto_apply_credit BOOLEAN NOT NULL DEFAULT false;

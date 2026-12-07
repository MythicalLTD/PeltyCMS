-- Client merge must re-point finalized invoices to the surviving customer.
-- Financial fields stay immutable; customer_id may change only when the
-- merge transaction sets pelty.allow_invoice_customer_reassign = '1'.
CREATE OR REPLACE FUNCTION invoices_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    numbering BOOLEAN;
    reassign BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.finalized_at IS NOT NULL THEN RAISE EXCEPTION 'finalized invoice cannot be deleted'; END IF;
        RETURN OLD;
    END IF;
    numbering := OLD.number IS NULL AND NEW.number IS NOT NULL AND NEW.status = 'paid';
    reassign := COALESCE(current_setting('pelty.allow_invoice_customer_reassign', true), '') = '1';
    IF OLD.finalized_at IS NOT NULL AND (
        (NEW.number IS DISTINCT FROM OLD.number AND NOT numbering) OR NEW.kind <> OLD.kind
        OR NEW.credit_for IS DISTINCT FROM OLD.credit_for
        OR (NEW.customer_id <> OLD.customer_id AND NOT reassign)
        OR NEW.currency <> OLD.currency OR NEW.subtotal <> OLD.subtotal OR NEW.tax_total <> OLD.tax_total
        OR NEW.total <> OLD.total OR (NEW.issued_at IS DISTINCT FROM OLD.issued_at AND NOT numbering)
        OR NEW.finalized_at IS DISTINCT FROM OLD.finalized_at OR NEW.status = 'draft'
    ) THEN
        RAISE EXCEPTION 'finalized invoice is immutable';
    END IF;
    RETURN NEW;
END $$;

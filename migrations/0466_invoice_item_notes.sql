-- Per-line staff notes (optionally shown to clients via invoice branding), and allow description/notes edits after issue.
-- Financial fields on finalized invoice lines stay immutable.
ALTER TABLE invoice_items
    ADD COLUMN notes TEXT NOT NULL DEFAULT '' CHECK (length(notes) <= 5000);

CREATE OR REPLACE FUNCTION invoice_items_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE inv UUID; fin TIMESTAMPTZ;
BEGIN
    inv := CASE WHEN TG_OP = 'DELETE' THEN OLD.invoice_id ELSE NEW.invoice_id END;
    SELECT finalized_at INTO fin FROM invoices WHERE id = inv;
    IF fin IS NOT NULL THEN
        IF TG_OP <> 'UPDATE' THEN
            RAISE EXCEPTION 'items of a finalized invoice are immutable';
        END IF;
        -- Description and notes may change after issue; money/links may not.
        IF NEW.invoice_id IS DISTINCT FROM OLD.invoice_id
            OR NEW.quantity IS DISTINCT FROM OLD.quantity
            OR NEW.unit_price IS DISTINCT FROM OLD.unit_price
            OR NEW.tax_rate IS DISTINCT FROM OLD.tax_rate
            OR NEW.amount IS DISTINCT FROM OLD.amount
            OR NEW.tax_amount IS DISTINCT FROM OLD.tax_amount
            OR NEW.service_id IS DISTINCT FROM OLD.service_id
            OR NEW.period_start IS DISTINCT FROM OLD.period_start
            OR NEW.period_end IS DISTINCT FROM OLD.period_end
            OR NEW.sort_order IS DISTINCT FROM OLD.sort_order
            OR NEW.tax_auto IS DISTINCT FROM OLD.tax_auto
            OR NEW.copied_from IS DISTINCT FROM OLD.copied_from
        THEN
            RAISE EXCEPTION 'items of a finalized invoice are immutable';
        END IF;
    END IF;
    IF TG_OP = 'UPDATE' AND OLD.invoice_id <> NEW.invoice_id THEN
        SELECT finalized_at INTO fin FROM invoices WHERE id = OLD.invoice_id;
        IF fin IS NOT NULL THEN RAISE EXCEPTION 'items of a finalized invoice are immutable'; END IF;
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END $$;

-- Product free trial / delayed billing (WHMCS Free Trial & Delayed Billing parity).
-- First invoice waives the product recurring charge and setup fee; next_due_date
-- is pinned to today + trial_days, then normal renewal billing resumes.
ALTER TABLE products ADD COLUMN trial_days INT
    CHECK (trial_days IS NULL OR trial_days BETWEEN 1 AND 3650);
-- Days applied at checkout (null = no trial on that line).
ALTER TABLE order_items ADD COLUMN trial_days INT
    CHECK (trial_days IS NULL OR trial_days BETWEEN 1 AND 3650);

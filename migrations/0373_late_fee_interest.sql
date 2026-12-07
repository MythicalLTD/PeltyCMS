-- Recurring percentage late fees ("interest"): allow one action per threshold
-- day, e.g. late_fee (first) and late_fee:33, late_fee:63 (interval repeats).
ALTER TABLE overdue_actions DROP CONSTRAINT overdue_actions_action_check;
ALTER TABLE overdue_actions ADD CONSTRAINT overdue_actions_action_check
    CHECK (action ~ '^(reminder:[0-9]{1,3}|late_fee(:[0-9]{1,3})?|suspend|terminate|auto_void)$');

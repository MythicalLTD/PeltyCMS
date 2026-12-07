-- Per-client WHMCS-style opt-out from overdue invoice reminder emails.
-- Late fees / suspend / terminate still apply; only reminder notices are skipped.
ALTER TABLE customers
    ADD COLUMN IF NOT EXISTS overdue_reminders_opt_out BOOLEAN NOT NULL DEFAULT false;

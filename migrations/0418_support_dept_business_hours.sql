-- Per-department weekday open/close windows (UTC). Empty array = 24/7.
-- Used for client/admin open-closed display and SLA business-minute clocks.
ALTER TABLE ticket_departments
    ADD COLUMN IF NOT EXISTS business_hours JSONB NOT NULL DEFAULT '[]'::jsonb;

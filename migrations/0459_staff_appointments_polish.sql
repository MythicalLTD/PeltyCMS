-- Staff appointment polish: time-of-day, assignee, and lifecycle status
-- (WHMCS-style callback tracking beyond a bare date list).
ALTER TABLE staff_appointments
    ADD COLUMN assigned_to UUID REFERENCES users(id) ON DELETE SET NULL,
    ADD COLUMN status TEXT NOT NULL DEFAULT 'scheduled'
        CHECK (status IN ('scheduled', 'completed', 'cancelled')),
    ADD COLUMN starts_at TIMESTAMPTZ,
    ADD COLUMN completed_at TIMESTAMPTZ;

UPDATE staff_appointments
SET starts_at = (scheduled_on::timestamp + time '09:00') AT TIME ZONE 'UTC'
WHERE starts_at IS NULL;

ALTER TABLE staff_appointments
    ALTER COLUMN starts_at SET NOT NULL;

CREATE INDEX staff_appointments_status_day
    ON staff_appointments (status, scheduled_on, starts_at);

CREATE INDEX staff_appointments_assignee
    ON staff_appointments (assigned_to, starts_at)
    WHERE status = 'scheduled' AND assigned_to IS NOT NULL;

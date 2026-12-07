-- Order/event mail polish: dedupe post-close ticket feedback requests.
ALTER TABLE tickets
    ADD COLUMN IF NOT EXISTS feedback_requested_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS tickets_feedback_requested_at_idx
    ON tickets (feedback_requested_at)
    WHERE feedback_requested_at IS NOT NULL AND rating IS NULL;
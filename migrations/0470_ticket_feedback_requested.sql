-- WHMCS-style post-close ticket feedback: track when the rating request was mailed.
ALTER TABLE tickets
    ADD COLUMN feedback_requested_at TIMESTAMPTZ;

CREATE INDEX tickets_feedback_requested_at_idx
    ON tickets (feedback_requested_at)
    WHERE feedback_requested_at IS NOT NULL AND rating IS NULL;

-- Optional post-close ticket feedback request email (links to existing client ratings UI).
-- Leave 0373–0427 free for parallel overnight work.
ALTER TABLE tickets
    ADD COLUMN IF NOT EXISTS feedback_requested_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS tickets_feedback_requested_at_idx
    ON tickets (feedback_requested_at)
    WHERE feedback_requested_at IS NOT NULL AND rating IS NULL;

INSERT INTO system_settings (key, value) VALUES
  ('support.feedback_request', '{"enabled": true}')
ON CONFLICT (key) DO NOTHING;

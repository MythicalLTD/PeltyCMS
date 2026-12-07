-- WHMCS Email Message Log admin filters: recipient (To), subject, status, date range.
CREATE INDEX IF NOT EXISTS email_log_recipient_created_idx
    ON email_log (lower(recipient), created_at DESC);
CREATE INDEX IF NOT EXISTS email_log_subject_created_idx
    ON email_log (lower(subject), created_at DESC);
CREATE INDEX IF NOT EXISTS email_log_status_created_idx
    ON email_log (status, created_at DESC);

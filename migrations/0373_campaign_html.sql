-- Optional full HTML body for mass-mail campaigns. Empty/NULL keeps the
-- plain-text → branded HTML path (same as email_templates).
ALTER TABLE mail_campaigns
    ADD COLUMN html TEXT
    CHECK (html IS NULL OR (char_length(html) BETWEEN 1 AND 100000));

-- Public network status page email subscribers (double opt-in).
CREATE TABLE network_status_subscribers (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email          CITEXT NOT NULL,
    locale         TEXT NOT NULL DEFAULT 'en' CHECK (length(locale) BETWEEN 2 AND 16),
    confirm_token  UUID NOT NULL DEFAULT gen_random_uuid(),
    unsub_token    UUID NOT NULL DEFAULT gen_random_uuid(),
    confirmed_at   TIMESTAMPTZ,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT network_status_subscribers_email_unique UNIQUE (email)
);
CREATE UNIQUE INDEX network_status_subscribers_confirm ON network_status_subscribers (confirm_token);
CREATE UNIQUE INDEX network_status_subscribers_unsub ON network_status_subscribers (unsub_token);
CREATE INDEX network_status_subscribers_active ON network_status_subscribers (confirmed_at)
    WHERE confirmed_at IS NOT NULL;

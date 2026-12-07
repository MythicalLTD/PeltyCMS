-- WHMCS-style client-area announcements: timed banners shown while a client
-- is logged in (dashboard / client shell). Separate from public news
-- announcements (`announcements` / `/announcements`).
CREATE TABLE client_announcements (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    title       TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    body        TEXT NOT NULL CHECK (length(body) BETWEEN 1 AND 5000),
    tone        TEXT NOT NULL DEFAULT 'info'
                CHECK (tone IN ('info', 'success', 'warning', 'danger')),
    link_url    TEXT NOT NULL DEFAULT '' CHECK (length(link_url) <= 500),
    starts_at   TIMESTAMPTZ NOT NULL,
    ends_at     TIMESTAMPTZ NOT NULL,
    enabled     BOOLEAN NOT NULL DEFAULT true,
    dismissible BOOLEAN NOT NULL DEFAULT true,
    sort_order  INT NOT NULL DEFAULT 0,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (ends_at > starts_at)
);
CREATE INDEX client_announcements_window
    ON client_announcements (starts_at, ends_at)
    WHERE enabled;

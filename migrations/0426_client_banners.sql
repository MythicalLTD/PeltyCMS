-- WHMCS-parity: dismissible client-area banners (operational alerts), separate from news announcements.
CREATE TABLE client_banners (
    id           UUID PRIMARY KEY,
    title        TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    body         TEXT NOT NULL DEFAULT '' CHECK (length(body) <= 2000),
    tone         TEXT NOT NULL DEFAULT 'info' CHECK (tone IN ('info', 'success', 'warning', 'danger')),
    link_url     TEXT NOT NULL DEFAULT '' CHECK (length(link_url) <= 500),
    link_label   TEXT NOT NULL DEFAULT '' CHECK (length(link_label) <= 80),
    starts_at    TIMESTAMPTZ,
    ends_at      TIMESTAMPTZ,
    is_active    BOOLEAN NOT NULL DEFAULT true,
    dismissible  BOOLEAN NOT NULL DEFAULT true,
    sort_order   INT NOT NULL DEFAULT 0,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (ends_at IS NULL OR starts_at IS NULL OR ends_at > starts_at)
);

CREATE INDEX client_banners_active_order ON client_banners (is_active, sort_order, created_at DESC);

CREATE TABLE client_banner_dismissals (
    banner_id    UUID NOT NULL REFERENCES client_banners(id) ON DELETE CASCADE,
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    dismissed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (banner_id, user_id)
);

CREATE INDEX client_banner_dismissals_user ON client_banner_dismissals (user_id);

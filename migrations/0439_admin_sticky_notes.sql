-- WHMCS-parity staff sticky notes on the admin home: personal or shared coloured notes.
CREATE TABLE admin_sticky_notes (
    id         UUID PRIMARY KEY,
    author_id  UUID REFERENCES users(id) ON DELETE SET NULL,
    body       TEXT NOT NULL CHECK (length(body) BETWEEN 1 AND 2000),
    color      TEXT NOT NULL DEFAULT 'yellow'
               CHECK (color IN ('yellow', 'blue', 'green', 'pink', 'purple')),
    shared     BOOLEAN NOT NULL DEFAULT FALSE,
    sort_order INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX admin_sticky_notes_visibility
    ON admin_sticky_notes (shared, author_id, sort_order, updated_at DESC);

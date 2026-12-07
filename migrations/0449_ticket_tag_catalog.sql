-- WHMCS-parity ticket tag catalog: admins create/rename/colour tags and
-- filter the ticket list by tag. Assignment rows stay in ticket_tags;
-- free-form assigns upsert into this catalog.
CREATE TABLE ticket_tag_catalog (
    tag        TEXT PRIMARY KEY
               CHECK (tag ~ '^[a-z0-9][a-z0-9_-]{0,39}$'),
    name       TEXT NOT NULL
               CHECK (length(name) BETWEEN 1 AND 60),
    color      TEXT NOT NULL DEFAULT 'secondary'
               CHECK (color IN ('default', 'secondary', 'destructive', 'outline')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO ticket_tag_catalog (tag, name)
SELECT DISTINCT tag, tag FROM ticket_tags
ON CONFLICT DO NOTHING;

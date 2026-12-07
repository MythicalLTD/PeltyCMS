-- Affiliate signup custom fields (WHMCS tblcustomfields type=affiliate).
-- Non-admin fields are collected when a client joins the affiliate program;
-- staff can manage definitions and per-affiliate values.
CREATE TABLE affiliate_fields (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 500),
    field_type  TEXT NOT NULL CHECK (field_type IN ('text','textarea','dropdown','checkbox','link')),
    options     TEXT[] NOT NULL DEFAULT '{}',
    required    BOOLEAN NOT NULL DEFAULT false,
    admin_only  BOOLEAN NOT NULL DEFAULT false,
    sort_order  INT NOT NULL DEFAULT 0,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE affiliate_field_values (
    affiliate_id UUID NOT NULL REFERENCES affiliates(id) ON DELETE CASCADE,
    field_id     UUID NOT NULL REFERENCES affiliate_fields(id) ON DELETE CASCADE,
    value        TEXT NOT NULL CHECK (length(value) <= 2000),
    PRIMARY KEY (affiliate_id, field_id)
);

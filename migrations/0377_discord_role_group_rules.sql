-- Default Discord role rules per product group (used when the product has no
-- product-specific rule in `discord_role_rules`).
CREATE TABLE discord_role_group_rules (
    group_id         UUID PRIMARY KEY REFERENCES product_groups(id) ON DELETE CASCADE,
    role_ids         TEXT[] NOT NULL CHECK (cardinality(role_ids) BETWEEN 1 AND 10),
    remove_on_expiry BOOLEAN NOT NULL DEFAULT true,
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);
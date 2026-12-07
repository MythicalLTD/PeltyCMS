-- WHMCS-parity reusable domain nameserver templates (named ns1/ns2/... sets).
CREATE TABLE domain_ns_templates (
    id          UUID PRIMARY KEY,
    name        TEXT NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    description TEXT NOT NULL DEFAULT '' CHECK (char_length(description) <= 500),
    nameservers TEXT[] NOT NULL,
    sort_order  INT NOT NULL DEFAULT 0,
    active      BOOLEAN NOT NULL DEFAULT TRUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX domain_ns_templates_name_ci
    ON domain_ns_templates (lower(btrim(name)));

CREATE INDEX domain_ns_templates_list
    ON domain_ns_templates (active, sort_order, name);

-- DNSSEC enable/disable + DS records at the registry (WHMCS-parity).
ALTER TABLE domains
    ADD COLUMN IF NOT EXISTS dnssec BOOLEAN NOT NULL DEFAULT FALSE;

CREATE TABLE IF NOT EXISTS domain_ds_records (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    domain_id UUID NOT NULL REFERENCES domains(id) ON DELETE CASCADE,
    key_tag INT NOT NULL CHECK (key_tag BETWEEN 0 AND 65535),
    algorithm INT NOT NULL CHECK (algorithm BETWEEN 1 AND 255),
    digest_type INT NOT NULL CHECK (digest_type BETWEEN 1 AND 255),
    digest TEXT NOT NULL CHECK (length(digest) BETWEEN 8 AND 256),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (domain_id, key_tag, algorithm, digest_type, digest)
);
CREATE INDEX IF NOT EXISTS domain_ds_records_domain ON domain_ds_records (domain_id);

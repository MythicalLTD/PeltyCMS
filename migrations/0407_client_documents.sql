-- WHMCS-style per-client files (`tblclientsfiles`): staff upload from the
-- customer profile; clients list/download non-admin-only files and may upload
-- their own. Bytes live in the DB (same pattern as downloads/KYC/attachments).
CREATE TABLE client_documents (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id  UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    uploaded_by  UUID REFERENCES users(id) ON DELETE SET NULL,
    title        TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    description  TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 2000),
    filename     TEXT NOT NULL CHECK (length(filename) BETWEEN 1 AND 120),
    content_type TEXT NOT NULL,
    size_bytes   BIGINT NOT NULL CHECK (size_bytes > 0 AND size_bytes <= 26214400),
    sha256       BYTEA NOT NULL,
    data         BYTEA NOT NULL,
    admin_only   BOOLEAN NOT NULL DEFAULT false,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX client_documents_customer_idx
    ON client_documents (customer_id, created_at DESC);

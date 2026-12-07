-- WHMCS-parity product downloadable files/links. Staff attach them on the
-- product; clients with an active service of that product may list/download.
-- Leave 0373–0441 free for parallel overnight work.
CREATE TABLE product_downloads (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id   UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    title        TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    description  TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 2000),
    kind         TEXT NOT NULL CHECK (kind IN ('file', 'link')),
    filename     TEXT CHECK (filename IS NULL OR length(filename) BETWEEN 1 AND 120),
    content_type TEXT,
    size_bytes   BIGINT CHECK (size_bytes IS NULL OR (size_bytes > 0 AND size_bytes <= 26214400)),
    sha256       BYTEA,
    data         BYTEA,
    url          TEXT CHECK (url IS NULL OR length(url) BETWEEN 1 AND 2000),
    sort_order   INT NOT NULL DEFAULT 0,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT product_downloads_kind_shape CHECK (
        (kind = 'file'
            AND filename IS NOT NULL
            AND content_type IS NOT NULL
            AND size_bytes IS NOT NULL
            AND sha256 IS NOT NULL
            AND data IS NOT NULL
            AND url IS NULL)
        OR
        (kind = 'link'
            AND url IS NOT NULL
            AND filename IS NULL
            AND content_type IS NULL
            AND size_bytes IS NULL
            AND sha256 IS NULL
            AND data IS NULL)
    )
);
CREATE INDEX product_downloads_product_idx
    ON product_downloads (product_id, sort_order, created_at);

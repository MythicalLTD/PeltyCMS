-- Keys must carry at least one permission scope (API already rejects empty lists).
ALTER TABLE api_keys
    ADD CONSTRAINT api_keys_scopes_nonempty CHECK (cardinality(scopes) > 0);
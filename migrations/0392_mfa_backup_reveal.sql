-- One-time sealed reveal of backup/recovery codes so the client can download
-- them as a file after generate. Plaintext is never kept after download or expiry.
CREATE TABLE user_mfa_backup_reveal (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    codes_enc BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX user_mfa_backup_reveal_expires ON user_mfa_backup_reveal (expires_at);

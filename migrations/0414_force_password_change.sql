-- WHMCS-style force password change: admin marks a user; next login (and every
-- authenticated request until they change it) is gated on a password update.
ALTER TABLE users ADD COLUMN IF NOT EXISTS force_password_change BOOLEAN NOT NULL DEFAULT false;

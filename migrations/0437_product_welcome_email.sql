-- WHMCS-parity product / group welcome email.
-- Template name sent when a service first becomes active (or after module create).
-- NULL on a product = inherit the group; empty string = do not send;
-- NULL/empty on a group = fall back to built-in new_service_info.
ALTER TABLE product_groups ADD COLUMN welcome_email TEXT;
ALTER TABLE products ADD COLUMN welcome_email TEXT;
ALTER TABLE services ADD COLUMN welcome_sent_at TIMESTAMPTZ;

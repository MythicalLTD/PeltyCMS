-- WHMCS parity polish: General → Ordering → require_email_verification also
-- gates opening client support tickets (same setting as product/domain orders).
-- Field lives in the existing `general_settings` JSON document. No schema change.
SELECT 1;

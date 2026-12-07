-- WHMCS parity: General settings → Ordering → require_email_verification.
-- Field lives in the existing `general_settings` JSON document (serde default
-- false). No schema change; this migration reserves 0417 and documents the
-- setting for operators reviewing migration history.
-- Leave 0413–0416 free for parallel overnight work.
SELECT 1;

-- Speed up per-service usage history charts (bandwidth/disk/CPU series).
CREATE INDEX IF NOT EXISTS usage_records_service_recorded ON usage_records (service_id, recorded_at DESC);
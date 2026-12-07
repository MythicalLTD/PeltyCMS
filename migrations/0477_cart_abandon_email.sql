-- Abandoned-cart recovery email polish: one-click unsubscribe tokens and
-- schedule defaults (compatible with parallel store.cart_abandon settings).
ALTER TABLE carts ADD COLUMN IF NOT EXISTS recovery_unsub_token UUID;
UPDATE carts SET recovery_unsub_token = gen_random_uuid() WHERE recovery_unsub_token IS NULL;
ALTER TABLE carts
    ALTER COLUMN recovery_unsub_token SET DEFAULT gen_random_uuid(),
    ALTER COLUMN recovery_unsub_token SET NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS carts_recovery_unsub_token_idx ON carts (recovery_unsub_token);

CREATE TABLE IF NOT EXISTS cart_marketing_opt_outs (
    email       CITEXT PRIMARY KEY,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO system_settings (key, value) VALUES
  ('store.cart_abandon', '{"enabled": true, "idle_hours": 2}')
ON CONFLICT (key) DO NOTHING;
-- Scheduled promos that apply at checkout without the customer entering a code.
ALTER TABLE coupons
    ADD COLUMN auto_apply BOOLEAN NOT NULL DEFAULT false;

CREATE INDEX coupons_auto_apply_active_idx ON coupons (auto_apply)
    WHERE auto_apply = true AND active = true;
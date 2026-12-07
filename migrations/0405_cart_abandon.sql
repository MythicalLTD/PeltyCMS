-- Abandoned cart reminder settings (idle hours before emailing).
-- Leave 0373–0400 free for parallel overnight work.
INSERT INTO system_settings (key, value) VALUES
  ('store.cart_abandon', '{"enabled": true, "idle_hours": 2}')
ON CONFLICT (key) DO NOTHING;

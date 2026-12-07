-- Softaculous / Installatron rows synced into vendor_catalog from cPanel servers.
CREATE INDEX IF NOT EXISTS vendor_catalog_installer_idx
  ON vendor_catalog (server_id, lower(config->>'auto_installer'))
  WHERE config ? 'auto_installer'
    AND lower(config->>'auto_installer') IN ('softaculous', 'installatron');
-- Softaculous Remote installer apps synced into vendor_catalog.
CREATE INDEX IF NOT EXISTS vendor_catalog_softaculous_installer_idx
  ON vendor_catalog (server_id, lower(config->>'installer_script'))
  WHERE lower(coalesce(config->>'auto_installer', '')) = 'softaculous'
     OR config ? 'installer_script';
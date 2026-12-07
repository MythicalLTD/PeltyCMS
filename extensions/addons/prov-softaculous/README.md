# Softaculous

Auto-provision Softaculous Remote (WHMCS Softaculous parity lite) from PeltyCMS orders

Official provisioning module for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who sell Softaculous Remote seats or want billing-driven script installs (WordPress and other Softaculous SIDs) with one-click client login.

## Features

- Create Softaculous Remote **users** when the customer pays (`act=adduser`)
- Optional **auto-install** of a Softaculous script (`soft` product field) when domain + FTP fields are set
- Suspend / unsuspend are no-ops (Softaculous Remote has no account suspend API)
- Terminate deletes the Remote user (`act=listuser&deluser=…`)
- Client **SSO / login** via Softaculous `createSession` → `rsid` redirect URL
- API key + API pass stay in Pelty secrets / server settings

## How it works

1. Install **Softaculous** from Admin → Addons (or ship this crate as a WASM addon).
2. Add a Softaculous Remote server: base URL, API key (secret), and `api_pass` server field.
3. Map a product to the Softaculous module. Optionally set `soft` (script ID, e.g. `26` for WordPress) and FTP fields for auto-install.
4. Customers check out as usual — Softaculous runs on the module queue.

## Requirements

- PeltyCMS with WASM addons enabled
- Softaculous Remote (or Enterprise admin API) credentials
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on MythicalLTD/PeltyCMS.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

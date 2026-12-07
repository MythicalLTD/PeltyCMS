# PaySafeCard

Accept PaySafeCard payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Gaming and digital stores that need prepaid voucher checkout (common in EU).

## Features

- Hosted PaySafeCard payment panel (redirect checkout)
- Server-to-server payment notifications with API re-fetch + capture
- Sandbox-first credentials (`apitest.paysafecard.com`)
- Runs as sandboxed WASM — no custom PHP on your panel
- API key stored in Pelty secrets

## How it works

1. Install **PaySafeCard** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your PaySafeCard REST API key, and enable the gateway.
3. Customers pay at checkout and are redirected to the PaySafeCard panel.

## Requirements

- PeltyCMS with WASM addons enabled
- PaySafeCard merchant test (or live) API key
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS
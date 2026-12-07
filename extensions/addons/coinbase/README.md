# Coinbase Commerce

Accept Coinbase Commerce crypto charges in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who want customers to pay invoices with cryptocurrency via Coinbase Commerce hosted checkout.

## Features

- Hosted Coinbase Commerce charge checkout (redirect)
- HMAC-signed webhook handling so paid invoices mark paid automatically
- Mock/sandbox-first maturity until verified against Coinbase
- Runs as sandboxed WASM — no custom PHP on your panel
- API key stored in Pelty secrets

## How it works

1. Install **Coinbase Commerce** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Commerce API key and webhook shared secret, and enable the gateway.
3. Customers pay at checkout and are redirected to the Coinbase Commerce charge page.

## Requirements

- PeltyCMS with WASM addons enabled
- Coinbase Commerce API key + webhook shared secret
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

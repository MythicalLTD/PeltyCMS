# Nuvei

Accept Nuvei Payment Page payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Stores that need Nuvei (SafeCharge) hosted Payment Page checkout with DMN webhooks and refunds.

## Features

- `openOrder` + Payment Page redirect (`/ppp/purchase.do?sessionToken=…`)
- DMN verification via `advanceResponseChecksum` (SHA-256)
- Refunds through `/refundTransaction.do`
- Sandbox-first: defaults to `ppp-test.nuvei.com` until `live` is enabled
- Runs as sandboxed WASM — no custom PHP on your panel
- Merchant secret key stored in Pelty secrets

## How it works

1. Install **Nuvei** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, set merchant id / site id, add your **test** merchant secret key, and enable the gateway.
3. Customers pay at checkout and are redirected to the Nuvei Payment Page.

## Requirements

- PeltyCMS with WASM addons enabled
- Nuvei merchant sandbox (or live) credentials: `merchantId`, `merchantSiteId`, secret key
- Outbound HTTPS from your panel to `ppp-test.nuvei.com` / `secure.safecharge.com`

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

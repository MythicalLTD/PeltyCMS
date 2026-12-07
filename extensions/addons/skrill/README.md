# Skrill (Moneybookers)

Accept Skrill Quick Checkout payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Merchants who need Skrill (formerly Moneybookers) wallet and card checkout with signed status callbacks.

## Features

- Secure Quick Checkout prepare (`prepare_only=1`) → redirect with `sid`
- Status URL verification via uppercase MD5 signature (`md5sig`)
- Two-step refunds through Skrill MQI (`refund.pl` prepare + execute)
- Sandbox-first: configure a Skrill test merchant before going live (same hosts)
- Runs as sandboxed WASM — no custom PHP on your panel
- Secrets stored in Pelty (pay-to email, merchant id, secret word, API/MQI password)

## How it works

1. Install **Skrill** from the Mythical marketplace inside Pelty Admin → Addons (or enable this vendored addon).
2. Open Pelty Admin → Payments, add your Skrill **test** merchant credentials, and enable the gateway.
3. Customers pay at checkout and are redirected to Skrill Quick Checkout.

## Requirements

- PeltyCMS with WASM addons enabled
- Skrill merchant account (test recommended first) with secret word + API/MQI password
- Outbound HTTPS from your panel to `pay.skrill.com` and `www.skrill.com`

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

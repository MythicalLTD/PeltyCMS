# 2Checkout (Verifone)

Accept 2Checkout / Verifone REST 6.0 payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who need 2Checkout (Verifone) redirect checkout and IPN settlement for invoices.

## Features

- REST API 6.0 order create with hosted redirect URL
- Sandbox-first (`TEST` payment type unless `live` is enabled)
- IPN form verification with length-prefixed HMAC-SHA256 (`SIGNATURE_SHA2_256`)
- Order refunds via REST
- Runs as sandboxed WASM — no custom PHP on your panel
- Merchant secret key stored in Pelty secrets

## How it works

1. Install **2Checkout (Verifone)** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your merchant code + secret key, and enable the gateway.
3. Customers pay at checkout and are redirected to 2Checkout.

## Requirements

- PeltyCMS with WASM addons enabled
- 2Checkout merchant code and secret key
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

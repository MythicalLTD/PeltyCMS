# Amazon Pay

Accept Amazon Pay (Checkout v2 / Pay with Amazon) in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

WHMCS-parity Amazon Pay for stores that want one-click Amazon account checkout.

## Features

- Hosted Amazon Pay redirect via Checkout Session API
- Sandbox-first credentials (`pay-api.amazon.com/sandbox/v2`)
- Webhook signature verify stub (shared-secret HMAC; SNS cert verify is TODO)
- Charge refund stub (`POST /charges/{id}/refunds`)
- Runs as sandboxed WASM — no custom PHP on your panel
- API keys stored in Pelty secrets

## How it works

1. Install **Amazon Pay** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Store ID, Public Key ID, private key PEM, and webhook secret; leave Live unchecked for sandbox.
3. Customers pay at checkout and are redirected to Amazon Pay.

## Requirements

- PeltyCMS with WASM addons enabled
- Amazon Pay merchant sandbox (or live) credentials from Seller Central
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

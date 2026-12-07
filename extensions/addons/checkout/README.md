# Checkout.com

Accept Checkout.com Hosted Payments Page payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Stores that need Checkout.com hosted checkout with signed webhooks and refunds.

## Features

- Hosted Payments Page (`POST /hosted-payments`) redirect checkout
- Webhook verification via `Cko-Signature` (HMAC-SHA256 of raw body)
- Refunds through `POST /payments/{id}/refunds` (resolves `hpp_…` session ids)
- Sandbox-first: defaults to `api.sandbox.checkout.com` until `live` is enabled
- Runs as sandboxed WASM — no custom PHP on your panel
- Secret key and webhook signature key stored in Pelty secrets

## How it works

1. Install **Checkout.com** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Checkout.com **sandbox** secret key and webhook signature key, set billing country if needed, and enable the gateway.
3. Customers pay at checkout and are redirected to the Checkout.com Hosted Payments Page.

## Requirements

- PeltyCMS with WASM addons enabled
- Checkout.com merchant sandbox (or live) secret API key and webhook signature key
- Outbound HTTPS from your panel to `api.sandbox.checkout.com` / `api.checkout.com` (or your NAS-prefixed host via `api_base`)

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

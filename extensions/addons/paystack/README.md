# Paystack

Accept Paystack payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

African and multi-currency stores that need Paystack hosted checkout (cards, bank, USSD, mobile money).

## Features

- Hosted Paystack Checkout (transaction initialize + redirect)
- Webhook verification via `x-paystack-signature` (HMAC-SHA512 of raw body)
- Refunds through the Paystack Refunds API
- Sandbox-first: use `sk_test_…` secret keys before going live
- Runs as sandboxed WASM — no custom PHP on your panel
- Secret key stored in Pelty secrets

## How it works

1. Install **Paystack** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Paystack **test** secret key, and enable the gateway.
3. Customers pay at checkout and are redirected to Paystack Checkout.

## Requirements

- PeltyCMS with WASM addons enabled
- Paystack merchant test (or live) secret key
- Outbound HTTPS from your panel to `api.paystack.co`

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

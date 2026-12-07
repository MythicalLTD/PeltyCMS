# GoCardless

Accept GoCardless payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who want customers to pay invoices without leaving Pelty checkout.

## Features

- **Direct Debit** checkout via Billing Request + mandate authorisation redirect
- **Signed webhooks** (`Webhook-Signature` HMAC) for `payments.confirmed`, failures, chargebacks, and refund events
- **Refunds** against the underlying payment once the Billing Request is fulfilled
- **Off-session** charging on saved mandates (recurring / autopay)
- Fits Pelty tax, credits, and multi-currency (AUD, CAD, DKK, EUR, GBP, NZD, SEK, USD)
- Runs as sandboxed WASM — no custom PHP on your panel
- Keys live in Pelty secrets, not in theme code

## How it works

1. Install **GoCardless** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-gocardless) inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your GoCardless keys, and enable the gateway on the products you sell.
3. Customers hit checkout / login / order flow as usual — GoCardless runs in the background.

## Requirements

- PeltyCMS with WASM addons enabled
- Working GoCardless credentials
- Outbound HTTPS from your panel

## Get it

**[GoCardless on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-gocardless)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

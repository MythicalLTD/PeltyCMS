# Stripe

Accept Stripe payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who want customers to pay invoices without leaving Pelty checkout.

## Features

- Take invoice and checkout payments through **Stripe**
- Signed webhook handling so paid invoices mark paid automatically
- Radar early fraud warnings and charge disputes flag as `payment.disputed` (WHMCS-parity)
- Fits Pelty tax, credits, refunds and multi-currency
- Runs as sandboxed WASM — no custom PHP on your panel
- Keys live in Pelty secrets, not in theme code

## Maturity

**sandbox** — Checkout, refunds, disputes and `radar.early_fraud_warning.*` mapping are covered by mock signed-webhook tests. Not verified against live Stripe Radar.

## How it works

1. Install **Stripe** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-stripe) inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Stripe keys, and enable the gateway on the products you sell.
3. Customers hit checkout / login / order flow as usual — Stripe runs in the background.

## Requirements

- PeltyCMS with WASM addons enabled
- Working Stripe credentials
- Outbound HTTPS from your panel

## Get it

**[Stripe on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-stripe)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

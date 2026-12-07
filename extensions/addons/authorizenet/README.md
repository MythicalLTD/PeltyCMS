# Authorize.net

Accept Authorize.net payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who want customers to pay invoices without leaving Pelty checkout.

## Features

- Take invoice and checkout payments through **Authorize.net**
- **CIM stored cards** for client auto-pay (Accept.js opaque data → customer profile)
- Off-session **charge_saved** against stored payment profiles
- Signed webhook handling so paid invoices mark paid automatically
- Fits Pelty tax, credits, refunds and multi-currency
- Runs as sandboxed WASM — no custom PHP on your panel
- Keys live in Pelty secrets, not in theme code

## How it works

1. Install **Authorize.net** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-authorizenet) inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Authorize.net keys, and enable the gateway on the products you sell.
3. Customers hit checkout / login / order flow as usual — Authorize.net runs in the background.
4. For **saved cards**, clients paste an Accept.js opaque token (`COMMON.…|dataValue` or bare value) under Billing → Payment methods; Pelty creates a CIM profile and can auto-pay unpaid invoices.

## Requirements

- PeltyCMS with WASM addons enabled
- Working Authorize.net credentials
- Outbound HTTPS from your panel

## Get it

**[Authorize.net on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-authorizenet)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

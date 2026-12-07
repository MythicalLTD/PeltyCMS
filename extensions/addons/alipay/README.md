# Alipay

Accept Alipay page-pay checkout in PeltyCMS (WHMCS Alipay / Antom-style parity scaffold)

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts serving customers who prefer Alipay can offer a sandbox-first OpenAPI page-pay redirect at checkout, with async trade notifications and refunds.

## Features

- OpenAPI `alipay.trade.page.pay` checkout (redirect)
- HMAC-signed notify stub + trade query re-fetch on webhook
- `alipay.trade.refund` refund stub
- Sandbox-first (`openapi-sandbox.dl.alipaydev.com`) until `live` is enabled
- Runs as sandboxed WASM — no custom PHP on your panel
- App credentials stored in Pelty secrets

## How it works

1. Install **Alipay** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Alipay `app_id` and `app_secret`, and enable the gateway.
3. Customers pay at checkout and are redirected to the Alipay cashier page.

## Requirements

- PeltyCMS with WASM addons enabled
- Alipay Open Platform sandbox (or live) application credentials
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

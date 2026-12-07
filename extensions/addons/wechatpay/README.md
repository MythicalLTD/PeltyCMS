# WeChat Pay

Accept WeChat Pay H5 checkout in PeltyCMS (WHMCS WeChat Pay V3 parity scaffold)

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts serving customers who prefer WeChat Pay can offer a sandbox-first APIv3 H5 redirect at checkout, with payment notifications and refunds.

## Features

- WeChat Pay APIv3 H5 transactions (redirect)
- HMAC-signed notify stub + out-trade-no re-fetch on webhook
- Domestic refunds stub (`/v3/refund/domestic/refunds`)
- Sandbox-first (defaults to `api.mch.weixin.qq.com`; set `live` when using production merchant credentials)
- Runs as sandboxed WASM — no custom PHP on your panel
- Merchant credentials stored in Pelty secrets

## How it works

1. Install **WeChat Pay** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your WeChat `app_id`, `mch_id`, APIv3 key and certificate serial, and enable the gateway.
3. Customers pay at checkout and are redirected to the WeChat H5 cashier.

## Requirements

- PeltyCMS with WASM addons enabled
- WeChat Pay merchant (APIv3) credentials
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

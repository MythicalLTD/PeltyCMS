# BitPay

Accept BitPay crypto invoice payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who want customers to pay invoices with cryptocurrency via BitPay hosted checkout.

## Features

- Hosted BitPay invoice checkout (redirect)
- Signed webhook/IPN stub so paid invoices mark paid automatically
- Refund stub against BitPay refunds API
- Sandbox-first (`test.bitpay.com`) until `live` is enabled
- Runs as sandboxed WASM — no custom PHP on your panel
- API token stored in Pelty secrets

## How it works

1. Install **BitPay** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your BitPay API token and webhook secret, and enable the gateway.
3. Customers pay at checkout and are redirected to the BitPay invoice page.

## Requirements

- PeltyCMS with WASM addons enabled
- BitPay merchant test (or live) API token
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

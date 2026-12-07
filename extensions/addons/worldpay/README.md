# Worldpay

Accept Access Worldpay hosted payment pages in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who need Worldpay (Access Worldpay) redirect checkout for invoices and store orders.

## Features

- Hosted Payment Pages redirect checkout (`POST /payment_pages`)
- Sandbox-first Try endpoint (`try.access.worldpay.com`)
- Signed event-notification stub for paid / failed / refunded
- Partial refunds via Access payments API
- Runs as sandboxed WASM — no custom PHP on your panel
- API username/password stored in Pelty secrets

## How it works

1. Install **Worldpay** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, set merchant entity + Try/live credentials, and enable the gateway.
3. Customers pay at checkout and are redirected to Worldpay Hosted Payment Pages.

## Requirements

- PeltyCMS with WASM addons enabled
- Access Worldpay Try (or live) username/password and merchant entity
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

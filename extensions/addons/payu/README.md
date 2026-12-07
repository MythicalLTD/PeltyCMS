# PayU

Accept PayU hosted redirect payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosting and digital merchants that need OpenPayU Europe-style redirect checkout
(Romania / Poland and related PayU markets). Latam WebCheckout is a separate
product family; this addon follows the OAuth + Orders v2.1 redirect flow.

## Features

- Hosted PayU payment page (redirect checkout via `redirectUri`)
- Signed `OpenPayU-Signature` notifications (MD5 / SHA-256 with second key)
- Sandbox-first credentials (`secure.snd.payu.com` until `live` is enabled)
- Optional refunds against the PayU `orderId`
- Runs as sandboxed WASM — no custom PHP on your panel
- OAuth client credentials stored in Pelty secrets

## How it works

1. Install **PayU** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add sandbox `client_id` / `client_secret` /
   `second_key` (and optional `pos_id`), leave **live** off, and enable the gateway.
3. Customers pay at checkout and are redirected to the PayU hosted page.

## Requirements

- PeltyCMS with WASM addons enabled
- PayU merchant sandbox (or live) POS credentials
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

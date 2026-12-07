# Klarna

Accept Klarna payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

EU-heavy storefronts that want Klarna pay-later / pay-now as a hosted redirect checkout.

## Features

- Klarna Payments session + Hosted Payment Page redirect
- Status-update callbacks verified by re-fetching the HPP session (unsigned by design)
- Order placement with auto-capture and Order Management refunds
- Sandbox-first credentials (`api.playground.klarna.com`)
- Runs as sandboxed WASM — no custom PHP on your panel
- API username/password stored in Pelty secrets

## How it works

1. Install **Klarna** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add your Klarna API username and password, and enable the gateway.
3. Customers pay at checkout and are redirected to Klarna Hosted Payment Page.

## Requirements

- PeltyCMS with WASM addons enabled
- Klarna merchant playground (or live) API credentials
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

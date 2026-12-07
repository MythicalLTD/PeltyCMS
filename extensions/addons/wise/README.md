# Wise

Wise (TransferWise) quotes, bank-transfer pay-in and balance payouts in PeltyCMS

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Merchants that settle invoices via Wise bank transfer / multi-currency balance and need outbound payouts or refunds through the same Platform API.

## Features

- Authenticated quotes (`POST /v3/profiles/{profileId}/quotes`)
- Bank-transfer style checkout instructions (or hosted pay-in redirect when the quote exposes a URI)
- Outbound refunds/payouts as funded BALANCE transfers
- Unsigned webhook stub for `transfers#state-change` / `balances#credit` (re-fetch via API)
- Sandbox-first credentials (`api.wise-sandbox.com`)
- Runs as sandboxed WASM — no custom PHP on your panel
- API token stored in Pelty secrets

## How it works

1. Install **Wise** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, set your Wise profile id, API token, and enable the gateway (sandbox on by default).
3. Customers pay at checkout with Wise/bank-transfer instructions; refunds create outbound transfers when a recipient account is configured.

## Requirements

- PeltyCMS with WASM addons enabled
- Wise Platform API token (sandbox or live) and business profile id
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

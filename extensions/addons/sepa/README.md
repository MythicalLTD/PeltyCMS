# SEPA Direct Debit

Accept SEPA Direct Debit payments in PeltyCMS checkout

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

WHMCS-parity starter for EU hosts that collect invoices by SEPA Direct Debit
mandate (creditor IBAN/BIC/CI) without a third-party PSP yet.

## Features

- Local mandate instructions at checkout (creditor name, IBAN, BIC, CI)
- Generated mandate reference per payment (`SEPA-…`)
- Signed settlement webhook stub (`X-Sepa-Signature`) for bank/ops callbacks
- Direct Debit settles days later — return URL stays pending until webhook
- Runs as sandboxed WASM — no custom PHP on your panel
- Webhook secret stored in Pelty secrets

## How it works

1. Install **SEPA Direct Debit** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, set creditor IBAN/BIC/CI and the webhook secret, then enable the gateway.
3. Customers pay at checkout and see SEPA mandate instructions; mark settled via webhook (or staff) once the bank confirms.

## Requirements

- PeltyCMS with WASM addons enabled
- SEPA Creditor Identifier (CI) and creditor IBAN
- Optional: HTTPS endpoint that can POST signed settlement events

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

# Mollie

Accept Mollie payments in PeltyCMS checkout — including **iDEAL** and **Bancontact**.

Official payment gateway for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Hosts who want Benelux and broader EU local methods (iDEAL, Bancontact, cards, SEPA) without a separate PSP per method. Mollie hosts the method picker unless you pin one method.

## Features

- Take invoice and checkout payments through **Mollie**
- Pin checkout to **iDEAL** or **Bancontact**, or leave **auto** for Mollie's hosted method list
- Unsigned Mollie webhooks are settled by re-fetching `tr_…` from the API
- Fits Pelty tax, credits, refunds and multi-currency
- Runs as sandboxed WASM — no custom PHP on your panel
- Keys live in Pelty secrets, not in theme code
- Sandbox-first: start with a Mollie `test_` API key

## Method selection

In Admin → Billing → Payment gateways → **Mollie**, set **Payment method**:

| Value | Behaviour |
| --- | --- |
| `auto` | Omit `method` — Mollie shows every method enabled on the profile |
| `ideal` | Force iDEAL (EUR; NL banks) |
| `bancontact` | Force Bancontact (EUR; BE cards) |

Set **Display name** to “iDEAL” or “Bancontact” when you pin a method so clients see the right label at pay-invoice. To offer both as separate buttons, enable two Mollie gateway rows (or one auto + one pinned) with different display names.

## How it works

1. Install **Mollie** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-mollie) inside Pelty Admin → Addons.
2. Open Pelty Admin → Payments, add a Mollie `test_` (sandbox) or `live_` API key, pick a payment method, and enable the gateway.
3. Customers hit checkout / invoice pay as usual — Mollie redirects with the chosen method.

## Requirements

- PeltyCMS with WASM addons enabled
- Mollie profile with Bancontact / iDEAL enabled for the methods you pin
- Outbound HTTPS from your panel to `api.mollie.com`

## Get it

**[Mollie on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/gateway-mollie)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS
Accept Mollie payments in PeltyCMS checkout
Hosts who want customers to pay invoices without leaving Pelty checkout.
- Signed webhook handling so paid invoices mark paid automatically
2. Open Pelty Admin → Payments, add your Mollie keys, and enable the gateway on the products you sell.
3. Customers hit checkout / login / order flow as usual — Mollie runs in the background.
- Working Mollie credentials
- Outbound HTTPS from your panel

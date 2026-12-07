# SSL reseller

Order SSL certificates through a reseller REST API (Sectigo / GoGetSSL / MarketConnect style) from PeltyCMS.

Official provisioning module for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Features

- Create certificate orders on payment (CSR, DCV method, approver email)
- Lifecycle: terminate cancels/revokes; suspend/unsuspend are no-ops
- Client actions: refresh status, resend validation, download PEM, reissue, renew
- Optional catalog sync (`GET /api/v1/catalog`) for Marketplace import
- Optional vendor portal SSO (`POST /api/v1/orders/{id}/login`) when the reseller supports it
- API tokens stay in Pelty secrets

## How it works

1. Install **SSL reseller** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/provisioning-ssl-reseller) (Admin → Addons).
2. Add a server with the reseller base URL and API key (Admin → Servers).
3. Map a product to the module (`ssl_product`, validity, DCV method) or import a catalog SKU from Marketplace.
4. Customers fill common name / optional CSR at checkout; manage the cert from the service module panel.

## Contract

`/api/v1` with Bearer API key:

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/account` | Connection test |
| GET | `/catalog` | Marketplace SKUs (optional) |
| POST | `/orders` | Place order |
| GET | `/orders/{id}` | Status |
| POST | `/orders/{id}/resend` | Resend DCV |
| POST | `/orders/{id}/reissue` | Reissue with CSR |
| POST | `/orders/{id}/renew` | Renew period |
| POST | `/orders/{id}/login` | Vendor portal SSO URL |
| GET | `/orders/{id}/certificate` | Download PEM |
| POST | `/orders/{id}/cancel` | Terminate |

Host automation (`ssl.daily`) sends expiry notices and auto-renews within 14 days of `valid_until`; paid renewal invoices also call renew.

Maturity is declared as `mock` until exercised against a live reseller sandbox.

## Requirements

- PeltyCMS with WASM addons enabled
- Reseller credentials and outbound HTTPS

## Support

Bugs for this addon → Issues on the PeltyCMS repo.  
Core → https://github.com/MythicalLTD/PeltyCMS

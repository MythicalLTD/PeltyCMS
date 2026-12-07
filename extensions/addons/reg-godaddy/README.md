# GoDaddy

Register and renew domains with GoDaddy, including DNS zone sync and DNSSEC DS publish.

Official domain registrar for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Resellers who sell domains next to hosting and need automated register / renew, plus DNS and DNSSEC at the registry.

## Features

- Availability checks against the official **GoDaddy** API
- Register, renew and transfer domains from Pelty orders
- Nameserver, contact, lock, and WHOIS privacy updates
- Full DNS zone replace + read (`replace_dns` / `get_dns`) with type validation
- DNSSEC enable / disable via v2 `dnssecRecords` (needs `customer_id` + DS)
- Sandboxed WASM registrar — credentials stay in the panel
- Maturity: **mock** (offline HTTP tests; not sandbox/live verified)

## How it works

1. Install **GoDaddy** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-godaddy) inside Pelty Admin → Addons.
2. Configure API key/secret. For DNSSEC, also set `customer_id` (customer UUID) and optionally `dnssec_records` (JSON DS array).
3. Open Pelty Admin → Domains, connect GoDaddy, sync TLDs, and sell domains like any other product.

## Requirements

- PeltyCMS with WASM addons enabled
- Working GoDaddy credentials
- Outbound HTTPS from your panel
- DNSSEC: customer UUID + DS records (settings or zone DS after signing in GoDaddy DNS)

## Get it

**[GoDaddy on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-godaddy)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

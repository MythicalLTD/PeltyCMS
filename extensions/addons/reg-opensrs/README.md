# OpenSRS

Register and renew domains with OpenSRS

Official domain registrar for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Resellers who sell domains next to hosting and need automated register / renew.

## Features

- Availability checks against the official **OpenSRS** API
- Register, renew and transfer domains from Pelty orders
- Nameserver assign (`ADVANCED_UPDATE_NAMESERVERS`) and contact updates
- DNS zone get/replace (`GET_DNS_ZONE` / `SET_DNS_ZONE`)
- DNSSEC disable clears registry DS via `SET_DNSSEC_INFO` (enable needs caller-supplied DS records — not a boolean auto-sign)
- Sandboxed WASM registrar — credentials stay in the panel

## How it works

1. Install **OpenSRS** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-opensrs) inside Pelty Admin → Addons.
2. Open Pelty Admin → Domains, connect OpenSRS, sync TLDs, and sell domains like any other product.
3. Customers hit checkout / login / order flow as usual — OpenSRS runs in the background.

## Requirements

- PeltyCMS with WASM addons enabled
- Working OpenSRS credentials
- Outbound HTTPS from your panel

## Get it

**[OpenSRS on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-opensrs)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

# Namecheap

Register and renew domains with Namecheap, including BasicDNS host sync.

Official domain registrar for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Resellers who sell domains next to hosting and need automated register / renew plus DNS host management on Namecheap BasicDNS.

## Features

- Availability checks against the official **Namecheap** API
- Register, renew and transfer domains from Pelty orders
- Nameserver, contact, registrar lock, and WhoisGuard updates
- Full DNS host replace + read (`replace_dns` / `get_dns`) with type validation
- DNSSEC: not available via the public API (use the Namecheap dashboard for DS)
- Sandboxed WASM registrar — credentials stay in the panel
- Maturity: **mock** (offline HTTP tests; not sandbox/live verified)

## How it works

1. Install **Namecheap** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-namecheap) inside Pelty Admin → Addons.
2. Open Pelty Admin → Domains, connect Namecheap, sync TLDs, and sell domains like any other product.
3. Customers hit checkout / login / order flow as usual — Namecheap runs in the background.

## Requirements

- PeltyCMS with WASM addons enabled
- Working Namecheap credentials (API user, key, username, whitelisted client IP)
- Outbound HTTPS from your panel
- DNS host sync only works while the domain uses Namecheap nameservers

## Get it

**[Namecheap on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-namecheap)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

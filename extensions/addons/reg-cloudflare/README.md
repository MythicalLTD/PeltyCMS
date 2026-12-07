# Cloudflare DNS

DNS host for PeltyCMS domains via the Cloudflare API (zones, records, DNSSEC).

Official DNS addon for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Use Cloudflare as the authoritative DNS host for domains you already register elsewhere (or for zones you manage in Cloudflare). Commerce (renew / transfer / lock / WHOIS) stays on a real registrar.

## Features

- Create a Cloudflare zone on domain “register”
- Full DNS zone replace + read (`replace_dns` / `get_dns`) with pagination and batch when available
- DNSSEC enable / disable
- Sandboxed WASM addon — API token stays in the panel
- Maturity: **mock** (offline HTTP tests; not sandbox/live verified)

## How it works

1. Install **Cloudflare DNS** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-cloudflare) inside Pelty Admin → Addons.
2. Configure an API token with Zone DNS edit rights (and Account if you create zones).
3. Point TLD pricing at `cloudflare` when you want Pelty to push DNS to Cloudflare; sync DNS from the domain DNS editor when needed.

## Requirements

- PeltyCMS with WASM addons enabled
- Cloudflare API token
- Outbound HTTPS from your panel

## Get it

**[Cloudflare DNS on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/registrar-cloudflare)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

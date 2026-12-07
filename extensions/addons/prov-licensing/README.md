# Licensing

WHMCS-style software licensing for PeltyCMS: mint license keys on create, verify them over a signed public API, and let clients reissue to clear installation bindings.

Official provisioning module for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Features

- Mint a license key (`PREFIX-XXXXX-…`) when the service is created
- Product flags: bind to domain, IP, and/or install directory
- Public verify endpoint (`POST /api/v1/licensing/verify`) signed with HMAC-SHA256 under the server API key
- Client actions: refresh binding status, reissue (clear binding)
- No remote panel — SSO is not applicable
- Signing secret stored as the server API key (min 16 characters)

## How it works

1. Install **Licensing** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/provisioning-licensing) (Admin → Addons).
2. Add a licensing “server” whose API key is the HMAC signing secret (Admin → Servers).
3. Map a product to the module and set `key_prefix` / bind flags.
4. Customers see the key on the service module panel; product software calls `/api/v1/licensing/verify`.

## Reissue

Reissue clears `bound_domain`, `bound_ip`, and `bound_directory` so the next successful verify can re-bind — the WHMCS Licensing Addon behaviour.

Maturity is declared as `mock` (local signing; no remote panel).

## Requirements

- PeltyCMS with WASM addons enabled
- A signing secret ≥ 16 characters on the licensing server

## Support

Bugs for this addon → Issues on the PeltyCMS repo.  
Core → https://github.com/MythicalLTD/PeltyCMS

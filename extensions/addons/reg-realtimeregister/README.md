# Realtime Register

Register and renew domains with Realtime Register

Official domain registrar for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Resellers who sell domains next to hosting and need automated register / renew.

## Features

- Availability checks against the official **Realtime Register** REST API
- Register, renew and transfer domains from Pelty orders
- Nameserver updates and DNS zone get/replace
- Sandboxed WASM registrar — credentials stay in the panel

## How it works

1. Install **Realtime Register** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Domains, connect Realtime Register with an API key and contact handles, then sell domains like any other product.
3. Customers hit checkout / login / order flow as usual — Realtime Register runs in the background.

## Requirements

- PeltyCMS with WASM addons enabled
- Working Realtime Register API key and customer / registrant handles
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

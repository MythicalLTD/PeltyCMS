# HEXONET

Register and renew domains with HEXONET

Official domain registrar for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Resellers who sell domains next to hosting and need automated register / renew.

## Features

- Availability checks against the official **HEXONET** ISPAPI
- Register, renew and transfer domains from Pelty orders
- Nameserver updates and DNS zone get/replace (UpdateDNSZone)
- Sandboxed WASM registrar — credentials stay in the panel

## How it works

1. Install **HEXONET** from the Mythical marketplace inside Pelty Admin → Addons.
2. Open Pelty Admin → Domains, connect HEXONET with login credentials and a contact handle, then sell domains like any other product.
3. Customers hit checkout / login / order flow as usual — HEXONET runs in the background.

## Requirements

- PeltyCMS with WASM addons enabled
- Working HEXONET credentials (OT&E entity `1234` or live `54cd`)
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

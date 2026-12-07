# cPanel / WHM

Auto-provision cPanel / WHM from PeltyCMS orders

Official provisioning module for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Providers who sell hosting, VPS, game panels or cloud and need auto-create on payment.

## Features

- Create services on **cPanel / WHM** when the customer pays
- Suspend, unsuspend and terminate follow the Pelty service lifecycle
- Map Pelty products to packages / plans on the remote panel
- API tokens stay in Pelty secrets
- MythicCloud panel linking for authenticated installs
- Softaculous / Installatron one-click installer SSO (per-product enable)
- Softaculous Remote / Installatron Server catalog sync for installer apps

## How it works

1. Install **cPanel / WHM** from the [Mythical marketplace](https://market.mythicalsystems.org/marketplace/product/provisioning-cpanel) inside Pelty Admin → Addons.
2. Open Pelty Admin → Products, map a product to the cPanel / WHM module, and save API credentials.
3. Customers hit checkout / login / order flow as usual — cPanel / WHM runs in the background.

## Requirements

- PeltyCMS with WASM addons enabled
- Working cPanel / WHM credentials
- Outbound HTTPS from your panel

## Get it

**[cPanel / WHM on Mythical Marketplace](https://market.mythicalsystems.org/marketplace/product/provisioning-cpanel)**

## Support

Bugs and questions for this addon → Issues on this repo.  
PeltyCMS core → https://github.com/MythicalLTD/PeltyCMS

# MailChannels Inbound

Auto-provision [MailChannels Inbound Filtering](https://www.mailchannels.com/) for PeltyCMS domain services.

Official provisioning module for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Status

**Mock / sandbox scaffold.** Lifecycle calls are implemented against the documented
Inbound Provisioning API (`POST/DELETE /inbound/v1/domains`, downstream addresses,
login links) and covered by in-process mock HTTP tests. Not verified against a live
MailChannels account.

## Features

- Create: provision a domain with subscription handle + downstream MX target
- Suspend / unsuspend: clear or restore downstream addresses (stops delivery)
- Terminate: de-provision the domain
- Custom: `status`, `set_downstream`, `login_link`
- SSO: MailChannels domain-admin login link

## Server setup

- **Base URL** (server `base_url`): `https://api.mailchannels.net/inbound/v1` (or a mock)
- **API key**: Host Console API key (`X-API-Key`)
- Product field `subscription_handle` (required)
- Product field `downstream_host` (default destination; checkout `domain` + optional override)

## Requirements

- PeltyCMS with WASM addons enabled
- MailChannels Inbound subscription + API key
- Outbound HTTPS from your panel

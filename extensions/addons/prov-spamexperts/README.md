# SpamExperts

Auto-provision [SpamExperts](https://www.spamexperts.com/) / N-able Mail Assure
domain filtering for PeltyCMS services.

Official provisioning module for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Status

**Mock / sandbox scaffold.** Calls follow the documented Control Panel API
(`/api/domain/add|remove|edit|filtering`, `/api/authticket/create`) and are covered
by in-process mock HTTP tests. Not verified against a live SpamExperts / Mail Assure
tenant.

## Features

- Create: add domain with destination host(s)
- Suspend / unsuspend: disable / enable incoming filtering
- Terminate: remove domain
- Custom: `status` (getroute), `set_destinations`, `login`
- SSO: Control Panel auth ticket → panel login URL

## Server setup

- **Base URL**: `https://api.antispamcloud.com` (or white-label / Local Cloud)
- **API key**: admin password (HTTP Basic with server `username`)
- Server field `username` (admin email / user with API access)
- Server field `panel_url` (default `https://login.antispamcloud.com`)
- Product field `destination` (default mail host)

## Requirements

- PeltyCMS with WASM addons enabled
- SpamExperts admin with Control Panel API enabled
- Outbound HTTPS from your panel

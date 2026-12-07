# Mailgun

Send PeltyCMS transactional mail through the Mailgun HTTP Messages API and ingest signed bounce webhooks.

Official mail transport for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Operators who already use Mailgun for deliverability and want HTTP API sending instead of SMTP relay.

## Features

- `POST /v3/{domain}/messages` multipart form send (text + HTML)
- Signed bounce / complaint webhook parsing (form or JSON event-data)
- US and EU API regions, optional `api_base` for local mocks
- Runs as sandboxed WASM — secrets stay in Pelty
- Marked **mock** maturity until exercised against Mailgun sandbox credentials

## How it works

1. Install **Mailgun** from Admin → Addons (or enable the bundled zip).
2. Configure domain, from address and private API key.
3. In Admin → Mail settings, choose provider **Mailgun** (or point SMTP at Mailgun; this addon is the HTTP path).
4. Set the Mailgun webhook URL to `/api/v1/webhooks/mail/mailgun` (or `/api/v1/addons/mail-mailgun/bounce`).

## Requirements

- PeltyCMS with WASM addons enabled
- Mailgun domain and private API key
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.

# Brevo

Send PeltyCMS transactional mail through the Brevo (Sendinblue) Transactional API and ingest bounce webhooks.

Official mail transport for [PeltyCMS](https://github.com/MythicalLTD/PeltyCMS).

## Why this addon

Operators who already use Brevo for campaigns or transactional mail and want HTTP API sending instead of SMTP.

## Features

- `POST /v3/smtp/email` JSON send (text + HTML)
- Bounce / complaint webhook parsing with shared-secret or body HMAC verification
- Optional `api_base` for local mocks (Brevo has no separate sandbox host)
- Runs as sandboxed WASM — secrets stay in Pelty
- Marked **mock** maturity until exercised against Brevo test credentials

## How it works

1. Install **Brevo** from Admin → Addons (or enable the bundled zip).
2. Configure sender email and API key.
3. In Admin → Mail settings, choose provider **Brevo**.
4. Set the Brevo webhook URL to `/api/v1/webhooks/mail/brevo` (or `/api/v1/addons/mail-brevo/bounce`) and the shared secret.

## Requirements

- PeltyCMS with WASM addons enabled
- Brevo API key with transactional email permission
- Outbound HTTPS from your panel

## Support

Bugs and questions for this addon → Issues on the PeltyCMS monorepo.

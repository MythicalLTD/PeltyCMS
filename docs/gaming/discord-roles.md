# Discord roles on purchase

Optional module `discord_roles` (Gaming pack). Gives buyers roles on your Discord server for what they bought and removes them again on expiry, refund or chargeback.

## Prerequisites

1. Enable the **Discord** sign-in addon (`sso-discord`) so buyers can link a Discord account.
2. Create a Discord bot, invite it to your server with **Manage Roles**, and place the bot role **above** every role it should assign.
3. Turn on the `discord_roles` module under Admin → Modules.

## Configuration

Admin → **Discord roles** (`settings.manage`):

| Setting | Purpose |
| --- | --- |
| Guild ID | Your Discord server id (17–20 digit snowflake) |
| Bot token | Stored sealed with the encryption key; never shown again after save |

### Rules

- **Product rule**: role ids for one catalog product (overrides group defaults).
- **Group default**: applies to all products in a product group that have no product rule.
- **Remove on expiry**: when enabled, suspend/terminate/cancel queues role removal; refunds and chargebacks always remove roles.

## Lifecycle

| Event | Action |
| --- | --- |
| `service.created` | Queue role **add** |
| `service.activated` | Queue role **add** (pending → active) |
| `service.unsuspended` | Queue role **add** |
| `invoice.paid` (renewal) | Queue role **add** for renewed services |
| `service.suspended` / `terminated` / `cancelled` | Queue role **remove** (if `remove_on_expiry`) |
| `order.refunded` / `invoice.refunded` / `payment.disputed` | Queue role **remove** |
| `user.identity_linked` (`discord`) | Process waiting jobs for that user |

Jobs wait in **Waiting** until the buyer links Discord (`user_identities`, provider `discord`). A role is not removed while another active service for the same buyer still grants it.

## API

- `GET/PUT /api/v1/admin/discord-roles` — guild + token status, product and group rules
- `PUT/DELETE /api/v1/admin/discord-roles/rules/{product_id}`
- `PUT/DELETE /api/v1/admin/discord-roles/group-rules/{group_id}`
- `GET /api/v1/admin/discord-roles/jobs` — queue
- `POST /api/v1/admin/discord-roles/jobs/{id}/retry`
- `POST /api/v1/admin/discord-roles/run` — process due jobs now

Worker kind: `discord.roles` (minute scheduler while the module is on).

## Operations

- Rate limits and Discord outages retry with back-off (up to 8 attempts).
- Unknown member (not in server) retries hourly.
- HTTP 403 (missing permission or role above bot) fails with a visible reason.
- Turning the module off stops new jobs and hides the admin page; roles already on Discord are not changed.
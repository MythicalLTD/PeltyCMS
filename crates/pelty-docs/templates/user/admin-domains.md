# Domains and registrars

{{nav:admin:domains}}

## Selling domains

Set TLD prices in Admin → Domains (the setup checklist asks for at least one TLD price if you sell domains). Clients search and order domains from **Domain search** and the store; registrations, transfers and renewals are carried out by the domain jobs, not during the web request:

- `domains.process` (every 5 minutes) sends pending registrations and transfers to the registrar. Accepted transfers stay **transferring** until the registrar reports completed or failed, and clients get the transfer-initiated email.
- `domains.daily` handles renewals, expiry, and polls in-flight transfer status (`pending` / `completed` / `failed`). Completed and failed transfers also send the matching email templates.

On a domain page, staff can refresh transfer status with **Refresh transfer status**. Clients see the same progress on their domain page.

On the **Pricing** tab you can select extensions and bulk-edit active state, group, or the per-TLD **Allow premium names** flag (WHMCS-style). **Price sync** can preview and apply registrar cost updates with margin rules, and optionally **add missing TLDs** from the registrar that are not yet on your price list. Global premium markup still lives under Price sync → Premium domains.

Clients manage nameservers, contacts, DNS, auto-renew, EPP codes and domain addons themselves (see [Client guide: domains](client-domains.md)). Staff can also reveal the EPP / transfer code on a domain (domain must be unlocked; the code is emailed to the client by default, same as WHMCS `DomainRequestEPPCode`).

Staff can **Sync with registrar** (expiry, status, nameservers and WHOIS contact when the registrar returns it) or **Refresh WHOIS contacts** alone from a domain’s detail page or the domains mass bar. Clients have the same WHOIS refresh on their domain page and in bulk actions.

## Registrars

Registrars are addons of kind `registrar`. Install, then configure their API credentials in the addon settings:

{{addons:registrar}}

Registrant verification emails (where a registry needs them) are sent by PeltyCMS; clients confirm at `/verify-registrant`.
Clients manage nameservers, contacts, DNS, auto-renew, registrar transfer lock, EPP codes and domain addons themselves (see [Client guide: domains](client-domains.md)). Staff can toggle the lock on a domain (or in bulk); sync also refreshes the lock state from the registrar when supported.
- `domains.daily` handles renewals and expiry, moving lapsed domains through grace → redemption → expired and recording `grace_period_ends` / `redemption_period_ends` on each domain.
Open a domain to see those deadlines alongside status and expiry. Clients manage nameservers, contacts, DNS, auto-renew, EPP codes and domain addons themselves (see [Client guide: domains](client-domains.md)).
Registrant verification emails (where a registry needs them) are sent by PeltyCMS; clients confirm at `/verify-registrant`. Staff can mark a contact verified on the domain page. When the registrar addon exposes contact-verification ops, sync pulls that status and mark-verified / resend also call the registrar.
## EPP message poll
Some registrars (including the mock registrar used in demos) expose an EPP message queue (RFC 5730 `<msgQ>`). In Admin → Domains → **EPP poll**:
- **Poll next** fetches one message and leaves it pending for staff review.
- **Acknowledge** confirms that message at the registrar so the next queue item becomes available.
- **Drain queue** polls and acknowledges up to 50 messages in one pass (WHMCS-style poll scripts).
`domains.daily` also drains supporting registrar queues automatically; messages stay in the audit table after acknowledgement.
- `domains.process` (every 5 minutes) sends pending registrations and transfers to the registrar.
- `domains.daily` handles renewals, expiry and registrar sync (expiry/status/nameservers for a batch of live domains).
On Admin → Domains you can turn scheduled registrar sync on or off, set the daily batch size and re-sync window, and see last-sync coverage (never / due / up to date). Each domain shows its last sync time; staff can also sync one domain (or a selection) immediately.
- `domains.daily` handles renewals, expiry, and renewal reminder emails.
Configure **Renewal reminders** under Admin → Domains (default 30 / 14 / 7 days before expiry). Each threshold is mailed once per domain term via the `domain_expiry` template.
Clients manage nameservers, contacts, DNS, auto-renew, EPP codes and domain addons themselves (see [Client guide: domains](client-domains.md)).
- `domains.daily` handles renewals and expiry.
Clients manage nameservers, contacts, DNS, auto-renew, EPP codes, WHOIS privacy and domain addons themselves (see [Client guide: domains](client-domains.md)). Staff can sync a domain to pull registrar status (including privacy) and toggle ID protection from the domain page.

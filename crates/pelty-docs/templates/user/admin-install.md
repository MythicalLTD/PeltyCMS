# Install PeltyCMS (nightly / alpha)

**PeltyCMS is in alpha testing.** There is no stable release yet. Nightly builds are published every day from the `develop` branch as `v0.1.0-nightly.YYYYMMDD` prereleases, plus a floating `nightly` release and Docker tag that always point at the newest build. You can install and use them today. Expect rough edges and breaking changes between nightlies, back up the database before you update, and report bugs on [GitHub](https://github.com/MythicalLTD/PeltyCMS/issues) or [Discord](https://discord.mythical.systems).

PeltyCMS is one server binary, `pelty-server`, plus a PostgreSQL 16+ database. The binary serves the API, the built frontend and these docs, runs the database migrations on start and runs the background scheduler, so no separate cron or worker is needed. Release archives include a `docs/` folder next to the binary (served at `/docs`); set `PELTY_DOCS_DIR` only if you move it.

## Requirements

- PostgreSQL 16 or newer: one you already run, the `db` service in Docker Compose, or the optional **local sidecar** (`PELTY_LOCAL_PG`) that downloads PostgreSQL binaries on first use (no Docker needed).
- Linux (x86_64, ARM64, i686, ARMv7), macOS (Intel, Apple Silicon) or Windows. Docker images are published for Linux.
- A domain with TLS in front of PeltyCMS (a reverse proxy such as nginx or Caddy). The server listens on plain HTTP.
- For building from source: Rust with the `wasm32-wasip2` target, Node.js 20+ (its corepack provides pnpm). No make or bash needed, so it builds on Windows too.

## Quick install (nightly)

On Linux and macOS, the install script downloads the nightly archive for your OS and CPU from GitHub Releases and unpacks it (default folder: `/opt/peltycms` as root, `~/.local/share/peltycms` otherwise):

```bash
curl -fsSL https://raw.githubusercontent.com/MythicalLTD/PeltyCMS/develop/scripts/install.sh | sh -s -- --nightly
```

Options: `--dir PATH` picks the folder, `--version vX.Y.Z` installs one specific release. On Debian, Ubuntu, Fedora, RHEL-likes or openSUSE, run it as root with `--package` to install the system package instead. The nightly package is `peltycms-dev` (the stable one, `peltycms`, conflicts with it and keeps your data when you switch). It comes with a systemd unit:

```bash
curl -fsSL https://raw.githubusercontent.com/MythicalLTD/PeltyCMS/develop/scripts/install.sh | sudo sh -s -- --nightly --package
```

On Windows, download `pelty-server-<version>-<target>-pc-windows-msvc.zip` from the [nightly release](https://github.com/MythicalLTD/PeltyCMS/releases/tag/nightly) and unpack it. Then start `pelty-server` in its folder. The first start in a terminal runs the setup wizard (see [From source](#from-source) for what it asks).

## Docker Compose (nightly)

The repository ships a `Dockerfile` and a `docker-compose.yml`. The compose file builds the image from source by default; to use the published nightly image instead, replace `build: .` under `app` with:

```yaml
    image: ghcr.io/mythicalltd/peltycms:nightly
```

Dated tags (`ghcr.io/mythicalltd/peltycms:v0.1.0-nightly.YYYYMMDD`) pin one build. Put the secrets in a `.env` file next to the compose file (never commit it), then start it and create the first admin:

```bash
docker compose up -d
docker compose run --rm app admin create you@example.com
```

The compose file refuses to start until `.env` contains `PELTY_EULA=true`, which confirms you accept the PeltyCMS EULA (`EULA.md`). The container keeps its own state in the `appdata` volume (`/data`): a generated `.env` with the encryption key (used when `PELTY_ENCRYPTION_KEY` is not set), `eula.txt`, installed addons and backups. Back it up with the database.

{{file:docker-compose.yml:yaml}}

The image runs `pelty-server serve`, listens on `0.0.0.0:8080` (`PELTY_BIND`), and has a health check on `/healthz`. The compose file binds it to `127.0.0.1:8080` so only your reverse proxy can reach it.

## Updating

**Admin > Updates** shows the running version and the latest release. It checks GitHub once a day; pick the **Nightly** channel there while PeltyCMS is in alpha (Stable is for releases from 1.0 on).

- **Binary install:** `pelty-server update --check` shows what is available, `pelty-server update` downloads and installs it (the same command works in the server console). It takes a backup first unless you pass `--no-backup`; `--yes` skips the question and `--version <x.y.z>` installs one specific version. Restart the server afterwards; migrations run on start.
- **Docker:** pull the new image and recreate the container: `docker compose pull && docker compose up -d` (or `docker pull ghcr.io/mythicalltd/peltycms:nightly`).
- **System package:** `pelty-server update` does not touch packages. On Debian/Ubuntu run `sudo apt update && sudo apt install --only-upgrade peltycms-dev`; on rpm systems run the install script with `--nightly --package` again. Then `sudo systemctl restart peltycms`.

## Binary install (no Docker)

Unpack a release archive (`pelty-server-<version>-<target>.tar.gz` / `.zip`) into a folder. It contains `pelty-server`, `docs/`, locales, README, EULA and LICENSE. Start it in that folder:

```bash
mkdir /srv/pelty && cd /srv/pelty
# copy or extract the archive here, then:
./pelty-server           # first start in a terminal: setup wizard, then the server starts
```

### Local PostgreSQL (optional)

If you do not already have a Postgres cluster, the setup wizard offers **Local PostgreSQL (download & manage)**. That sets `PELTY_LOCAL_PG=true`, downloads platform binaries once into `data/pg/dist`, keeps the data directory under `data/pg/data`, and listens on `127.0.0.1` only. Headless:

```bash
pelty-server setup --yes --accept-eula --local-pg \
  --public-url https://billing.example.com --admin-email you@example.com
```

Manage it with `pelty-server pg start|stop|status|download`. The sidecar is left running when `serve` exits (restart-friendly); stop it explicitly with `pg stop`. Prefer a managed Postgres for multi-instance or production HA.

The managed cluster is only ever the one in `data/pg/data`. If another program already listens on the chosen port (a system PostgreSQL, a sidecar started from another install folder, an editor or SSH port forward), setup and `serve` do not try to log in to it: the managed cluster starts on the next free port and `DATABASE_URL` in `.env` is updated. When setup runs again over an existing `data/pg/data` (for example after a failed first attempt), the `pelty` role gets the new password through PostgreSQL single-user mode; data is never deleted. Only a cluster that holds no databases yet is re-created when that reset fails.

#### Troubleshooting: `password authentication failed for user "pelty"`

Builds before 2026-11-19 connected to whatever already listened on 127.0.0.1:5432 and saved a new random password for it, so a fresh install failed on every start when port 5432 was taken (often by another PostgreSQL or an editor port forward). Current builds fix this by themselves on the next start. To recover a folder from an older build by hand:

1. Stop the server. If `data/pg/data` exists and holds nothing you need (a fresh install), delete the `data/pg/data` folder (keep `data/pg/dist`, the downloaded binaries).
2. Run `pelty-server setup` again and pick **Local PostgreSQL**; it chooses a free port if 5432 is busy.
3. To see what holds the port: `netstat -ano | findstr :5432` (Windows) or `ss -ltnp 'sport = :5432'` (Linux).

The error text ends with `at line N`: that is a line number in the PostgreSQL server source, not in `.env`.

## From source

```bash
cargo xtask build   # frontend, server binary, addon zips and these docs
mkdir /srv/pelty && cd /srv/pelty
/path/to/pelty-server           # first start in a terminal: setup wizard, then the server starts
```

The first start in a terminal runs a setup wizard. It asks for:

- the license notice (PeltyCMS is free software under the GNU AGPL v3 or later; see LICENSE, EULA.md, and COMMERCIAL.md for the optional Premium);
- the database (local download, or an existing URL; a missing database can be created);
- the listen address, public URL, reverse proxy and HTTPS;
- company name and email, default currency, language and time zone;
- the first administrator's name and email (generated or typed password, never echoed);
- optional outgoing email with a test email;
- optional captcha (built-in or a bundled provider with its keys);
- optional advanced settings (log level, sessions, sign-in rate limit, database pool, backups).

Before saving you see a summary per section and can edit any of them. It saves `.env` and `eula.txt`, applies the settings after the migrations, prints the next steps and keeps running. Run `pelty-server setup` to change these answers later.

### Behind a reverse proxy

The wizard's proxy question sets `PELTY_TRUSTED_PROXIES`: `127.0.0.1,::1` for nginx, Caddy or Apache on the same machine, the published Cloudflare ranges for Cloudflare, or your own IPs/CIDRs. Only requests from those addresses may set `X-Forwarded-For`, `X-Real-IP`, `CF-Connecting-IP` and `X-Forwarded-Proto`; the client IP then drives rate limits, sessions and the audit log. From any other address the headers are removed. More ranges can be added in **Admin > Security**. Use a public `https://` URL and answer yes to HTTPS so cookies are marked Secure.

### Uploads, background jobs and Redis

- **Upload limits**: `PELTY_UPLOAD_ATTACHMENT_MB` (50, also the maximum), `_AVATAR_MB` (2), `_KYC_MB` (20), `_DOWNLOAD_MB` (25), `_IMPORT_MB` (5) and `_ADDON_MB` (64, also the maximum). They set the request body limit and the size check of each upload. The per-file limits in General settings and KYC settings still apply below them. Raise your proxy's limit too (nginx `client_max_body_size`).
- **Scheduler**: every instance runs queued jobs (`PELTY_WORKER_CONCURRENCY` per batch, default 10). The built-in scheduler queues the due tasks (recurring billing and invoices, overdue notices, autopay, reminders, domain renewals, ticket escalation, mail piping, exchange rates, ...) every `PELTY_SCHEDULER_INTERVAL_SECS` (60). Per-task on/off and the schedule are under **Admin > Automation**: every task can get a five-field cron expression (company time zone) with a preview of its next runs, and keeps its built-in interval until you set one; the wizard can set the daily billing hour. With `PELTY_SCHEDULER=false`, run `pelty-server cron run` from system cron every minute (`--schedule-only` queues without running). Tasks are deduplicated, so overlapping runs are harmless. `pelty-server cron run <task>` queues and runs one task now (for example `billing.recurring`); in the server console, `cron list`, `cron run <task>`, `cron enable|disable <task>`, `cron schedule <task> "<m h dom mon dow>"` (or `default`) and `cron history <task> [n]` manage the same tasks, including scheduled addon jobs and addon cron jobs (`<addon-id>:<name>`). A task whose runs fail `PELTY_CRON_MAX_FAILURES` times in a row (default 5; retries of one run count once) is disabled automatically ("tripped"): it is audited, staff with the jobs permission get an email, and it shows as tripped in Admin > Automation and `cron list` until you reset it there or with `cron reset <task>`. Runs missed while no scheduler was running are skipped; set a task to `run_once` (Admin > Automation, or `cron missed <task> run_once`) to run it once when a scheduler starts or takes over as leader.
- **Several instances**: with `PELTY_REDIS_URL`, an admin change on one instance (settings, security policy, SMTP, translations, theme, plugins, addons and gateways) is published on Redis and the other instances reload it from the database; console `cluster` lists the live instances and the scheduler leader. Addon packages must be present on every instance (shared `extensions/addons` folder or the same image).
- **Redis (optional)**: with `PELTY_REDIS_URL` (any Redis 2.6 or newer), rate-limit counters are shared by all instances and only one instance at a time (the holder of a lease renewed each pass) runs the scheduler. If Redis is unreachable each instance falls back to local counters and scheduling. The console `status` command shows the Redis health. In Docker Compose: `docker compose --profile redis up` and `PELTY_REDIS_URL=redis://redis:6379/0`.

### Without questions

```bash
pelty-server setup --yes --accept-eula --db-url postgres://pelty:secret@localhost/pelty \
  --public-url https://billing.example.com --admin-email you@example.com
# or: --local-pg instead of --db-url (downloads PostgreSQL into data/pg)
```

This uses defaults for everything not given (`--bind`, `--admin-password`, `--admin-name`, or `PELTY_ADMIN_EMAIL` / `PELTY_ADMIN_PASSWORD`), creates the database if needed and prints a generated password once. To configure by hand instead, use `--no-setup` and edit the files:

```bash
/path/to/pelty-server --no-setup   # creates .env, data folders and eula.txt, then exits
# edit .env (DATABASE_URL, PELTY_PUBLIC_URL, ...), read EULA.md, set eula=true in eula.txt
/path/to/pelty-server admin create you@example.com
/path/to/pelty-server --no-setup   # serve (runs migrations first)
```

Under systemd or Docker there is no terminal, so the wizard never runs there. In a container the server prints a hint instead; run the wizard once with a terminal attached: `docker run -it --rm -v pelty:/data <image> pelty-server setup` or `docker compose run --rm app pelty-server setup`.

### Logs

Like a Minecraft server, `pelty-server` (serve and setup) writes everything it prints, including startup and fatal errors, to `logs/latest.log` in the server folder, as plain text without colours. On the next start the previous file is compressed to `logs/YYYY-MM-DD-N.log.gz` (UTC date of its last line, `N` counts up per day). Archives older than `PELTY_LOG_RETENTION_DAYS` (default 30, `0` keeps all) are deleted. `PELTY_LOG_DIR` moves the folder, `PELTY_LOG_FILE=false` turns the file off; the level follows `RUST_LOG` and the console's `log level`. Standard output is unchanged, so Docker and systemd logs keep working (in Docker the folder is `/data/logs`). One-shot commands such as `cron run`, `pg ...` or `admin create` do not touch the folder.

Game store deliveries have their own log: **Admin > Game delivery** lists every command sent to a game server with its time, status, attempts and the server's response; the **Logs** button on a server in **Admin > Game servers** opens it filtered to that server. Password placeholders stay as `{key}` in the log.

Like a Minecraft server, `pelty-server` sets up the folder it starts in. The bootstrap never overwrites a file (only the wizard edits `.env`, after you confirm), and every created file or folder is printed. `serve` exits until `eula.txt` says `eula=true` or `PELTY_EULA=true` is set. Started in a terminal it opens a console (`help`, `status`, `addons install <zip>`, `admin reset-password <email>`, `log level debug`, `stop`, ...). The console is off automatically under systemd or Docker, and `--no-console` turns it off explicitly.

`admin create <email> [--name "Display Name"]` reads the password from `PELTY_ADMIN_PASSWORD` or the first line of standard input. `admin login [<email>]` lets you pick an active admin and opens a sign-in link in your browser; over SSH it prints the link instead. The link works once, expires after 5 minutes and still asks for two-factor when it is on. `cargo xtask help` lists every developer command; see [CLI](developers/cli.md) for all commands, including the WHMCS, Blesta and Paymenter importers.

## Migrating from WHMCS

`pelty-server import whmcs` copies a WHMCS installation into PeltyCMS. It works from a plain SQL export, so no MySQL server has to be reachable from PeltyCMS:

```sh
# on the WHMCS host
mysqldump --single-transaction --default-character-set=utf8mb4 whmcs > whmcs.sql
# on the PeltyCMS host ($cc_encryption_hash is in WHMCS' configuration.php)
export WHMCS_CC_ENCRYPTION_HASH='...'
pelty-server import whmcs --file whmcs.sql --dry-run   # report only, nothing is written
pelty-server import whmcs --file whmcs.sql
```

The console has the same command (`import whmcs --file whmcs.sql --dry-run`). Prefer the SQL export path: it is what CI covers (`crates/pelty-import/tests` fixtures).

### Live MySQL (optional)

A binary built with `--features whmcs-mysql` can also read a live database:

```bash
cargo build -p pelty-server --release --features whmcs-mysql
# Dry-run against a staging WHMCS DB (nothing is written to PeltyCMS):
pelty-server import whmcs --dsn 'mysql://user:pass@127.0.0.1:3306/whmcs' \
  --cc-hash "$WHMCS_CC_ENCRYPTION_HASH" --dry-run
```

Or set `WHMCS_DSN` / `WHMCS_CC_ENCRYPTION_HASH`. The live loader uses the same column map as the dump importer. Smoke-test checklist before a production cutover:

1. `--dry-run` on a copy of production WHMCS; confirm created/skipped counts and warnings.
2. Real import into an empty PeltyCMS database; spot-check clients, services, invoices, tickets.
3. Client login with a WHMCS password; first success upgrades the hash to Argon2id.
4. Re-enter server API keys if the run was without `cc_encryption_hash` (servers import disabled).

What is imported: currencies, client groups, clients and their contacts, product groups, products and pricing, configurable options, product addons, servers, services (linked to their server, with the control-panel username), service addons, custom fields, domains, invoices with their items, transactions and refunds, client credit, ticket departments, tickets and replies, announcements, knowledgebase categories and articles, promotions (percentage and fixed-amount; other types are reported and skipped) and tax rules.

* **Dry run first.** `--dry-run` runs the whole import in a transaction and rolls it back, so its report (created / already imported counts and warnings) is exactly what the real run will do.
* **Re-runnable.** Every imported row is recorded, so running the import again only adds what is new. An invoice whose number already exists is skipped with a warning.
* **Passwords.** WHMCS login hashes (bcrypt from WHMCS 8 `tblusers`, or the old `md5(salt + password)`) are kept. Clients sign in with their WHMCS password, and the first successful login replaces the hash with Argon2id. Accounts with any other hash type must use "forgot password".
* **Server credentials.** Server passwords are decrypted with the WHMCS `cc_encryption_hash` (`--cc-hash`, or `WHMCS_CC_ENCRYPTION_HASH`, which keeps it out of the process list) and stored encrypted with `PELTY_ENCRYPTION_KEY`. An API token (`accesshash`) is preferred over the password. Without the hash or the key, servers are imported disabled: re-enter their key in Admin > Servers.
* **Card data is never imported.** Stored card numbers, bank details and `tblcreditcards` / `tblpaymethods` are not read. Clients add a payment method again.

## Required configuration

Only a few environment variables are needed to run in production:

{{env:DATABASE_URL,PELTY_ENCRYPTION_KEY,PELTY_PUBLIC_URL,PELTY_COOKIE_SECURE,PELTY_BIND}}

`PELTY_ENCRYPTION_KEY` encrypts stored secrets (server API keys, gateway and addon secrets). Keep it safe and keep it the same across restarts: secrets saved with one key cannot be read with another.

Everything else (company details, currencies, mail, gateways, tax, security policy) is configured in the admin area and stored in the database. Continue with [First-run setup](admin-setup.md).

## All environment variables

{{env}}

Generated from the code; the developer reference [Configuration](developers/configuration.md) also shows which file reads each variable.

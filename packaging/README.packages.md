# PeltyCMS system packages

Built from the Linux **gnu** release archives (glibc 2.28): `amd64`, `arm64`,
`i386`, and `armhf` (`.deb` / `.rpm`).

| Package | Channel |
|---|---|
| `peltycms` | stable releases (GitHub `v*` tags) |
| `peltycms-dev` | nightly builds from `develop` |

The two conflict with each other; installing one replaces the other and keeps
your configuration and data.

## Files

| Path | What |
|---|---|
| `/usr/bin/pelty-server` | server / unified CLI binary |
| `/usr/bin/pelty` | same binary (preferred short name) |
| `/etc/peltycms/peltycms.env` | configuration (kept on upgrade) |
| `/var/lib/peltycms` | data: `.env` link, logs, addons, backups, eula |
| `peltycms.service` | systemd unit, runs as user `peltycms` |

After changing the configuration: `sudo systemctl restart peltycms`.

## First start

1. Set `DATABASE_URL` and `PELTY_PUBLIC_URL` in `/etc/peltycms/peltycms.env`
2. `sudo systemctl enable --now peltycms`
3. Create an admin from the data dir (so the `.env` link is found):
   `sudo -u peltycms -H bash -lc 'cd /var/lib/peltycms && pelty user create you@example.com --role admin'`

## Upgrades

Prefer your package manager (the in-binary updater is for bare `.tar.gz` / `.zip` archives, not `.deb` / `.rpm`):

    sudo apt update && sudo apt install --only-upgrade peltycms     # Debian / Ubuntu
    sudo dnf upgrade peltycms                                        # Fedora / RHEL

Switch to nightly with `sudo apt install peltycms-dev` (or back with `peltycms`).

## Apt repository

    sudo install -d -m 0755 /etc/apt/keyrings
    curl -fsSL https://apt.mythicalsystems.org/repository/keys/public.gpg \
      | sudo gpg --dearmor -o /etc/apt/keyrings/mythicalsystems.gpg
    echo "deb [signed-by=/etc/apt/keyrings/mythicalsystems.gpg] https://apt.mythicalsystems.org/repository/MythicalSystems/ stable main" \
      | sudo tee /etc/apt/sources.list.d/mythicalsystems.list
    sudo apt update && sudo apt install peltycms

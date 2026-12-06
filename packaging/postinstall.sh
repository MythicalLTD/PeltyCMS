#!/bin/sh
# deb: postinst configure [old-version]   rpm: %post 1 = install, 2 = upgrade
set -e

action=install
case "${1:-}" in
  configure) [ -n "${2:-}" ] && action=upgrade ;;
  1) action=install ;;
  2) action=upgrade ;;
  abort-*|triggered) exit 0 ;;
esac

if ! getent group peltycms >/dev/null 2>&1; then
  groupadd --system peltycms
fi
if ! getent passwd peltycms >/dev/null 2>&1; then
  nologin=/usr/sbin/nologin
  [ -x "$nologin" ] || nologin=/sbin/nologin
  useradd --system --gid peltycms --home-dir /var/lib/peltycms --no-create-home \
    --shell "$nologin" --comment "PeltyCMS" peltycms
fi

install -d -m 0750 -o peltycms -g peltycms /var/lib/peltycms
install -d -m 0750 -o peltycms -g peltycms /var/lib/peltycms/backups
chown -R peltycms:peltycms /var/lib/peltycms

# Secrets live in the env file: root + service group only.
chown root:peltycms /etc/peltycms/peltycms.env
chmod 0640 /etc/peltycms/peltycms.env

# Bootstrap expects a cwd .env; keep it in sync with the system config once.
if [ ! -e /var/lib/peltycms/.env ]; then
  ln -s /etc/peltycms/peltycms.env /var/lib/peltycms/.env
fi

# Accept EULA for package installs (operator already accepted by installing).
if [ ! -f /var/lib/peltycms/eula.txt ]; then
  printf 'eula=true\n' > /var/lib/peltycms/eula.txt
  chown peltycms:peltycms /var/lib/peltycms/eula.txt
  chmod 0640 /var/lib/peltycms/eula.txt
fi

if [ -d /run/systemd/system ]; then
  systemctl daemon-reload >/dev/null 2>&1 || true
  if [ "$action" = upgrade ]; then
    systemctl try-restart peltycms.service >/dev/null 2>&1 || true
  else
    # Enable/start only when configured — otherwise the next boot would
    # start an unconfigured service and Restart=always would crash-loop.
    if grep -qE '^DATABASE_URL=.+' /etc/peltycms/peltycms.env 2>/dev/null; then
      systemctl enable peltycms.service >/dev/null 2>&1 || true
      systemctl restart peltycms.service >/dev/null 2>&1 || true
    fi
  fi
fi

if [ "$action" = install ]; then
  cat <<'EOF'

  PeltyCMS is installed.

  1. Edit the config and set at least DATABASE_URL and PELTY_PUBLIC_URL:
       sudo nano /etc/peltycms/peltycms.env
  2. Start (or restart) the service:
       sudo systemctl enable --now peltycms
  3. Create the first admin (from the data dir so `.env` is found):
       sudo -u peltycms -H bash -lc 'cd /var/lib/peltycms && pelty user create you@example.com --role admin --name Admin'

  CLI:      sudo -u peltycms -H bash -lc 'cd /var/lib/peltycms && pelty help'
  Logs:     journalctl -u peltycms -f
  Data:     /var/lib/peltycms
  Upgrade:  sudo apt install --only-upgrade peltycms   |   sudo dnf upgrade peltycms

EOF
fi
exit 0

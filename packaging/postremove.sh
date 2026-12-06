#!/bin/sh
# deb: postrm remove|purge|upgrade|...   rpm: %postun 0 = erase, 1 = upgrade
set -e

if [ -d /run/systemd/system ]; then
  systemctl daemon-reload >/dev/null 2>&1 || true
fi

case "${1:-}" in
  remove|0)
    if [ -d /var/lib/peltycms ] && ! command -v pelty-server >/dev/null 2>&1; then
      echo "PeltyCMS removed. Your data is kept in /var/lib/peltycms and /etc/peltycms."
    fi
    ;;
  purge)
    # Keep /etc/peltycms when the conflicting package (peltycms ↔ peltycms-dev) is still installed.
    if command -v pelty-server >/dev/null 2>&1; then
      echo "PeltyCMS package purged, but another PeltyCMS package is still installed; keeping /etc/peltycms."
    else
      rm -rf /etc/peltycms
      echo "PeltyCMS purged. Data in /var/lib/peltycms was kept; delete it manually if you no longer need it."
    fi
    ;;
esac
exit 0
